// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rules for the regime map (Patch 17, ADR-0013).
//!
//! Like the taxonomy and case validators, this one never stops at the first problem: one run
//! shows them all. A problem fails validation. A *note* is something worth knowing that does not
//! fail it (a row still waiting for a primary source, Spanish text awaiting a reader). A *todo* is
//! an open item a maintainer wrote on a row.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

use serde::Deserialize;

use crate::claims::{is_date, is_https_url, Bi};
use crate::taxonomy::loader::load_dir as load_taxonomy;
use crate::taxonomy::validate::is_snake_case;
use crate::taxonomy::Issue;

use super::{
    load, Event, Instrument, InstrumentKind, InstrumentStatus, Meta, RegimeMap, Row, SourceKind,
};

/// Words that state a legal conclusion in Nancy's own voice. The map holds what a primary source
/// says, a subject match and questions; it never says that something is, or is not, lawful, covered
/// or regulated. A net with holes: a rule the list does not know is caught by the lawyer's review.
const CONCLUSIVE: &[&str] = &[
    // English
    "is illegal",
    "are illegal",
    "illegal",
    "unlawful",
    "violates",
    "violation of",
    "breaches",
    "is lawful",
    "is legal",
    "not regulated",
    "unregulated",
    "is not covered",
    "are not covered",
    "not protected",
    "no law",
    "loophole",
    // Spanish
    "ilegal",
    "ilícito",
    "viola",
    "violan",
    "infringe",
    "no está regulad",
    "no están regulad",
    "sin regulación",
    "no está cubiert",
    "no están cubiert",
    "no está protegid",
    "vacío legal",
    "laguna legal",
];

/// The first banned phrase found in `text`, matched as whole words, ignoring case.
pub fn conclusive_wording(text: &str) -> Option<&'static str> {
    let low = text.to_lowercase();
    CONCLUSIVE.iter().copied().find(|phrase| {
        low.match_indices(phrase).any(|(at, _)| {
            let before = low[..at].chars().next_back();
            let after = low[at + phrase.len()..].chars().next();
            // A phrase may end in a stem ("regulad"), so only the start must be a word start.
            let starts_word = before.is_none_or(|c| !c.is_alphanumeric());
            let ends_word = phrase.ends_with("regulad")
                || phrase.ends_with("cubiert")
                || phrase.ends_with("protegid")
                || after.is_none_or(|c| !c.is_alphanumeric());
            starts_word && ends_word
        })
    })
}

/// One taxonomy term, as the map needs it.
#[derive(Debug, Clone)]
pub struct Term {
    pub id: String,
    pub en: String,
    pub es: String,
    pub deprecated: bool,
}

/// One record of the Externado database, as listed locally: an id, a name and a link.
#[derive(Debug, Clone, Deserialize)]
pub struct ExternadoRecord {
    pub id: String,
    pub name: String,
    pub url: String,
}

#[derive(Debug, Deserialize)]
struct ExternadoList {
    #[serde(default)]
    elements: Vec<ExternadoRecord>,
}

/// Where the local list of Externado record ids lives, inside a taxonomy directory.
const EXTERNADO_LIST: &str = "crosswalk/targets/externado.yaml";

/// The ids and labels of the taxonomy axes the map refers to, and the Externado record list.
#[derive(Debug, Clone, Default)]
pub struct TaxonomyIds {
    pub version: Option<String>,
    pub axes: BTreeMap<String, Vec<Term>>,
    pub externado: Vec<ExternadoRecord>,
}

impl TaxonomyIds {
    /// Read a taxonomy directory. Problems in it are returned, not hidden.
    pub fn load(dir: &Path) -> (Self, Vec<Issue>) {
        let loaded = load_taxonomy(dir);
        let mut axes = BTreeMap::new();
        for entry in &loaded.axes {
            let name = entry.file_stem().to_string();
            let terms = entry
                .axis
                .terms
                .iter()
                .filter_map(|term| {
                    let id = term.id.clone()?;
                    let label = term.label.as_ref();
                    Some(Term {
                        en: label
                            .and_then(|l| l.en.clone())
                            .unwrap_or_else(|| id.clone()),
                        es: label
                            .and_then(|l| l.es.clone())
                            .unwrap_or_else(|| id.clone()),
                        id,
                        deprecated: term.deprecated,
                    })
                })
                .collect();
            axes.insert(name, terms);
        }
        // The list is optional: a taxonomy without it simply has no Externado links to check.
        let externado = std::fs::read_to_string(dir.join(EXTERNADO_LIST))
            .ok()
            .and_then(|text| serde_saphyr::from_str::<ExternadoList>(&text).ok())
            .map(|list| list.elements)
            .unwrap_or_default();
        (
            TaxonomyIds {
                version: loaded.version,
                axes,
                externado,
            },
            loaded.issues,
        )
    }

    pub fn has(&self, axis: &str, id: &str) -> bool {
        self.term(axis, id).is_some()
    }

    pub fn externado_record(&self, id: &str) -> Option<&ExternadoRecord> {
        self.externado.iter().find(|r| r.id == id)
    }

    pub fn term(&self, axis: &str, id: &str) -> Option<&Term> {
        self.axes.get(axis)?.iter().find(|t| t.id == id)
    }
}

/// How many rows there are, and how many a lawyer has reviewed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    pub instruments: usize,
    pub instruments_reviewed: usize,
    pub events: usize,
    pub events_reviewed: usize,
    pub rows: usize,
    pub rows_reviewed: usize,
}

impl Counts {
    pub fn of(map: &RegimeMap) -> Counts {
        Counts {
            instruments: map.instruments.len(),
            instruments_reviewed: map
                .instruments
                .iter()
                .filter(|i| i.review.is_reviewed())
                .count(),
            events: map.events.len(),
            events_reviewed: map.events.iter().filter(|e| e.review.is_reviewed()).count(),
            rows: map.rows.len(),
            rows_reviewed: map.rows.iter().filter(|r| r.review.is_reviewed()).count(),
        }
    }

    pub fn total(&self) -> usize {
        self.instruments + self.events + self.rows
    }

    pub fn reviewed(&self) -> usize {
        self.instruments_reviewed + self.events_reviewed + self.rows_reviewed
    }
}

/// Outcome of validating a regime directory.
#[derive(Debug, Default)]
pub struct Report {
    pub issues: Vec<Issue>,
    /// Worth knowing, does not fail validation.
    pub notes: Vec<String>,
    /// Open items written on rows, as `location: text`.
    pub todo: Vec<String>,
    pub map: Option<RegimeMap>,
    pub taxonomy: TaxonomyIds,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }

    pub fn counts(&self) -> Counts {
        self.map.as_ref().map(Counts::of).unwrap_or_default()
    }
}

/// Load and validate the regime files in `dir` against the taxonomy at `taxonomy_dir`.
pub fn validate_path(dir: &Path, taxonomy_dir: &Path) -> Report {
    let (taxonomy, mut issues) = TaxonomyIds::load(taxonomy_dir);
    let map = match load(dir) {
        Ok(map) => map,
        Err(more) => {
            issues.extend(more);
            return Report {
                issues,
                taxonomy,
                ..Report::default()
            };
        }
    };
    let (found, notes, todo) = check(&map, &taxonomy);
    issues.extend(found);
    Report {
        issues,
        notes,
        todo,
        map: Some(map),
        taxonomy,
    }
}

fn location<M: Meta>(m: &M) -> String {
    format!("{}.{}", m.what(), m.id())
}

fn check_bi(issues: &mut Vec<Issue>, loc: &str, field: &str, text: &Bi) {
    if text.en.trim().is_empty() {
        issues.push(Issue::new(
            loc,
            format!("{field}: the English text is empty"),
        ));
    }
    if text.es.trim().is_empty() {
        issues.push(Issue::new(
            loc,
            format!("{field}: the Spanish text is empty"),
        ));
    }
    for (lang, value) in [("English", &text.en), ("Spanish", &text.es)] {
        if let Some(phrase) = conclusive_wording(value) {
            issues.push(Issue::new(
                loc,
                format!(
                    "{field}: the {lang} text says '{phrase}', which states a legal conclusion. \
                     Say what a source says, or ask a question"
                ),
            ));
        }
    }
}

fn host(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://")?;
    rest.split(['/', '?', '#']).next()
}

/// An address on the Chamber of Deputies' site, where a bill's status must be read.
pub fn is_chamber_url(url: &str) -> bool {
    is_https_url(url)
        && host(url).is_some_and(|h| {
            let h = h.split(':').next().unwrap_or(h);
            h == "camara.cl" || h.ends_with(".camara.cl")
        })
}

/// The rules every row follows: id, as-of date, sources and review.
fn check_common<M: Meta>(m: &M, issues: &mut Vec<Issue>, notes: &mut Vec<String>) {
    let loc = location(m);
    if !is_snake_case(m.id()) {
        issues.push(Issue::new(&loc, "the id must be lowercase snake_case"));
    }
    if !is_date(m.as_of()) {
        issues.push(Issue::new(&loc, "as_of must be a date, YYYY-MM-DD"));
    }

    let sources = m.sources();
    if sources.is_empty() {
        issues.push(Issue::new(&loc, "no sources"));
    }
    let mut seen = BTreeSet::new();
    for (n, source) in sources.iter().enumerate() {
        let at = n + 1;
        if !is_https_url(&source.url) {
            issues.push(Issue::new(
                &loc,
                format!("source {at}: the address must be https and contain no spaces or quotes"),
            ));
        }
        if !seen.insert(source.url.as_str()) {
            issues.push(Issue::new(&loc, format!("source {at}: listed twice")));
        }
        if let Some(date) = &source.retrieved {
            if !is_date(date) {
                issues.push(Issue::new(
                    &loc,
                    format!("source {at}: retrieved must be a date, YYYY-MM-DD, or null"),
                ));
            } else if is_date(m.as_of()) && date.as_str() > m.as_of() {
                issues.push(Issue::new(
                    &loc,
                    format!("source {at}: retrieved is after the as-of date"),
                ));
            }
        }
    }
    let has_primary = sources.iter().any(|s| s.kind == SourceKind::Primary);
    let has_official = sources
        .iter()
        .any(|s| s.kind == SourceKind::OfficialSummary);
    if !sources.is_empty() && !has_primary && !has_official {
        issues.push(Issue::new(
            &loc,
            "needs a primary source or an official summary; secondary sources alone are not enough",
        ));
    }
    let unseen_primary =
        |s: &&super::Source| s.kind == SourceKind::Primary && s.retrieved.is_none();

    for item in m.open_items() {
        if item.trim().is_empty() {
            issues.push(Issue::new(&loc, "an open item is empty"));
        }
    }

    let review = m.review();
    if review.is_reviewed() {
        if review.by.as_deref() != Some("lawyer") {
            issues.push(Issue::new(
                &loc,
                "a reviewed row needs review.by: lawyer (a role, never a name)",
            ));
        }
        match review.date.as_deref() {
            Some(date) if is_date(date) => {
                if is_date(m.as_of()) && date < m.as_of() {
                    issues.push(Issue::new(
                        &loc,
                        "the review date is before the as-of date: the lawyer reviewed older text",
                    ));
                }
            }
            _ => issues.push(Issue::new(
                &loc,
                "a reviewed row needs review.date, YYYY-MM-DD",
            )),
        }
        if !has_primary {
            issues.push(Issue::new(&loc, "a reviewed row needs a primary source"));
        }
        for source in sources.iter().filter(unseen_primary) {
            issues.push(Issue::new(
                &loc,
                format!(
                    "primary source {} has not been seen (retrieved is null), so a review rests on text nobody read",
                    source.url
                ),
            ));
        }
        if !m.open_items().is_empty() {
            issues.push(Issue::new(
                &loc,
                "a reviewed row still has open items: settle them first",
            ));
        }
    } else {
        if review.by.is_some() || review.date.is_some() {
            issues.push(Issue::new(
                &loc,
                "an unreviewed row must not name a reviewer or a review date",
            ));
        }
        if !has_primary {
            notes.push(format!(
                "{loc}: no primary source yet; one is needed before a lawyer can review it"
            ));
        } else if sources.iter().any(|s| unseen_primary(&s)) {
            notes.push(format!(
                "{loc}: a primary source has not been seen yet (retrieved is null); it must be before review"
            ));
        }
    }
}

fn check_instrument(
    i: &Instrument,
    taxonomy: &TaxonomyIds,
    issues: &mut Vec<Issue>,
    notes: &mut Vec<String>,
) {
    let loc = location(i);
    check_common(i, issues, notes);
    if i.citation.trim().is_empty() {
        issues.push(Issue::new(&loc, "the citation is empty"));
    }
    check_bi(issues, &loc, "title", &i.title);
    if let Some(note) = &i.status_note {
        check_bi(issues, &loc, "status_note", note);
    }
    if let Some(term) = &i.regime_term {
        if !taxonomy.has("regime", term) {
            issues.push(Issue::new(
                &loc,
                format!("regime_term '{term}' is not a term of the taxonomy's regime axis"),
            ));
        }
    }

    let mut externado = BTreeSet::new();
    for id in &i.externado {
        if taxonomy.externado_record(id).is_none() {
            issues.push(Issue::new(
                &loc,
                format!("externado '{id}' is not in the local Externado list ({EXTERNADO_LIST} in the taxonomy)"),
            ));
        }
        if !externado.insert(id.as_str()) {
            issues.push(Issue::new(
                &loc,
                format!("externado '{id}' is listed twice"),
            ));
        }
    }

    // A bill is in progress and a decision is decided; nothing else may claim either.
    let consistent = match i.kind {
        InstrumentKind::Bill => i.status == InstrumentStatus::InProgress,
        InstrumentKind::CourtDecision => i.status == InstrumentStatus::Decided,
        _ => matches!(
            i.status,
            InstrumentStatus::InForce | InstrumentStatus::NotYetInForce
        ),
    };
    if !consistent {
        issues.push(Issue::new(
            &loc,
            format!(
                "status {} does not fit kind {}",
                i.status.as_str(),
                i.kind.as_str()
            ),
        ));
    }

    if let Some(change) = &i.scheduled_change {
        if !is_date(&change.date) {
            issues.push(Issue::new(
                &loc,
                "scheduled_change.date must be a date, YYYY-MM-DD",
            ));
        }
        check_bi(issues, &loc, "scheduled_change.what", &change.what);
    }

    // A bill's status is read on the Chamber's site by a person (Patch 17, acceptance box 3).
    let verified = i.status_verified_on.is_some() || i.status_verified_url.is_some();
    if i.kind != InstrumentKind::Bill {
        if verified {
            issues.push(Issue::new(
                &loc,
                "status_verified_on and status_verified_url are for bills only",
            ));
        }
    } else {
        match (&i.status_verified_on, &i.status_verified_url) {
            (Some(date), Some(url)) => {
                if !is_date(date) {
                    issues.push(Issue::new(
                        &loc,
                        "status_verified_on must be a date, YYYY-MM-DD",
                    ));
                }
                if !is_chamber_url(url) {
                    issues.push(Issue::new(
                        &loc,
                        "status_verified_url must be an https address on camara.cl: the status is read on the Chamber's site",
                    ));
                }
            }
            (None, None) => {
                if i.review.is_reviewed() {
                    issues.push(Issue::new(
                        &loc,
                        "a reviewed bill needs status_verified_on and status_verified_url: a person must read its status on the Chamber's site",
                    ));
                } else {
                    notes.push(format!(
                        "{loc}: the bill's status has not been verified on the Chamber's site"
                    ));
                }
            }
            _ => issues.push(Issue::new(
                &loc,
                "status_verified_on and status_verified_url go together",
            )),
        }
    }
}

fn check_event(
    e: &Event,
    instruments: &BTreeMap<&str, &Instrument>,
    issues: &mut Vec<Issue>,
    notes: &mut Vec<String>,
) {
    let loc = location(e);
    check_common(e, issues, notes);
    if !is_date(&e.date) {
        issues.push(Issue::new(&loc, "date must be a date, YYYY-MM-DD"));
    }
    check_bi(issues, &loc, "text", &e.text);
    if e.instruments.is_empty() {
        issues.push(Issue::new(
            &loc,
            "an event must name at least one instrument",
        ));
    }
    for id in &e.instruments {
        match instruments.get(id.as_str()) {
            None => issues.push(Issue::new(&loc, format!("unknown instrument '{id}'"))),
            Some(instrument) => {
                if e.review.is_reviewed() && !instrument.review.is_reviewed() {
                    issues.push(Issue::new(
                        &loc,
                        format!("reviewed, but instrument '{id}' is not: a reviewed row cannot rest on an unreviewed one"),
                    ));
                }
            }
        }
    }
}

fn check_row(
    r: &Row,
    instruments: &BTreeMap<&str, &Instrument>,
    taxonomy: &TaxonomyIds,
    issues: &mut Vec<Issue>,
    notes: &mut Vec<String>,
) {
    let loc = location(r);
    check_common(r, issues, notes);
    check_bi(issues, &loc, "title", &r.title);

    for (axis, ids) in [
        ("harm_type", &r.harm_types),
        ("data_layer", &r.data_layers),
        ("context", &r.contexts),
    ] {
        let mut seen = BTreeSet::new();
        for id in ids {
            if !taxonomy.has(axis, id) {
                issues.push(Issue::new(
                    &loc,
                    format!("'{id}' is not a term of the taxonomy's {axis} axis"),
                ));
            }
            if !seen.insert(id.as_str()) {
                issues.push(Issue::new(&loc, format!("{axis} '{id}' is listed twice")));
            }
        }
    }

    if r.plausibly_covered_by.is_empty() {
        issues.push(Issue::new(
            &loc,
            "plausibly_covered_by is empty: say which instruments plausibly bear on this",
        ));
    }
    let mut linked = BTreeSet::new();
    for link in &r.plausibly_covered_by {
        match instruments.get(link.instrument.as_str()) {
            None => issues.push(Issue::new(
                &loc,
                format!("unknown instrument '{}'", link.instrument),
            )),
            Some(instrument) => {
                if r.review.is_reviewed() && !instrument.review.is_reviewed() {
                    issues.push(Issue::new(
                        &loc,
                        format!(
                            "reviewed, but instrument '{}' is not: a reviewed row cannot rest on an unreviewed one",
                            link.instrument
                        ),
                    ));
                }
            }
        }
        if !linked.insert(link.instrument.as_str()) {
            issues.push(Issue::new(
                &loc,
                format!("instrument '{}' is listed twice", link.instrument),
            ));
        }
        check_bi(issues, &loc, "plausibly_covered_by.why", &link.why);
    }

    let mut gap_ids = BTreeSet::new();
    for gap in &r.gaps {
        if !is_snake_case(&gap.id) {
            issues.push(Issue::new(
                &loc,
                format!("gap id '{}' must be lowercase snake_case", gap.id),
            ));
        }
        if !gap_ids.insert(gap.id.as_str()) {
            issues.push(Issue::new(
                &loc,
                format!("gap id '{}' is used twice", gap.id),
            ));
        }
        check_bi(issues, &loc, &format!("gap {}", gap.id), &gap.text);
    }
}

fn duplicates<'a>(ids: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut seen = HashSet::new();
    let mut again = Vec::new();
    for id in ids {
        if !seen.insert(id) {
            again.push(id);
        }
    }
    again
}

/// Check a loaded map against the taxonomy. Returns problems, notes and todos.
pub fn check(map: &RegimeMap, taxonomy: &TaxonomyIds) -> (Vec<Issue>, Vec<String>, Vec<String>) {
    let mut issues = Vec::new();
    let mut notes = Vec::new();

    for (file, ids) in [
        (
            "instruments.yaml",
            map.instruments
                .iter()
                .map(|i| i.id.as_str())
                .collect::<Vec<_>>(),
        ),
        (
            "timeline.yaml",
            map.events.iter().map(|e| e.id.as_str()).collect(),
        ),
        (
            "coverage.yaml",
            map.rows.iter().map(|r| r.id.as_str()).collect(),
        ),
    ] {
        for id in duplicates(ids.into_iter()) {
            issues.push(Issue::new(file, format!("duplicate id '{id}'")));
        }
    }
    let mut terms = BTreeMap::new();
    for instrument in &map.instruments {
        if let Some(term) = &instrument.regime_term {
            if let Some(first) = terms.insert(term.as_str(), instrument.id.as_str()) {
                issues.push(Issue::new(
                    format!("instrument.{}", instrument.id),
                    format!("regime_term '{term}' is already used by '{first}'"),
                ));
            }
        }
    }

    // First occurrence wins: a duplicate id was reported above.
    let mut by_id: BTreeMap<&str, &Instrument> = BTreeMap::new();
    for instrument in &map.instruments {
        by_id.entry(instrument.id.as_str()).or_insert(instrument);
    }

    for instrument in &map.instruments {
        check_instrument(instrument, taxonomy, &mut issues, &mut notes);
    }
    for event in &map.events {
        check_event(event, &by_id, &mut issues, &mut notes);
    }
    for row in &map.rows {
        check_row(row, &by_id, taxonomy, &mut issues, &mut notes);
    }

    // A date a law schedules must appear on the timeline, for that instrument.
    for instrument in &map.instruments {
        if let Some(change) = &instrument.scheduled_change {
            let on_timeline = map.events.iter().any(|e| {
                e.date == change.date && e.instruments.iter().any(|id| id == &instrument.id)
            });
            if !on_timeline {
                issues.push(Issue::new(
                    format!("instrument.{}", instrument.id),
                    format!(
                        "scheduled change on {} has no timeline event for this instrument on that date",
                        change.date
                    ),
                ));
            }
        }
    }

    // Every kind of incident in the taxonomy needs a row (Patch 17, step 2).
    if let Some(terms) = taxonomy.axes.get("harm_type") {
        for term in terms.iter().filter(|t| !t.deprecated) {
            if !map.rows.iter().any(|r| r.harm_types.contains(&term.id)) {
                issues.push(Issue::new(
                    format!("harm_type.{}", term.id),
                    "no coverage row names this kind of incident",
                ));
            }
        }
    } else {
        issues.push(Issue::new(
            "taxonomy",
            "no harm_type axis found, so coverage cannot be checked",
        ));
    }
    for axis in ["data_layer", "context"] {
        for term in taxonomy
            .axes
            .get(axis)
            .into_iter()
            .flatten()
            .filter(|t| !t.deprecated)
        {
            let named = map.rows.iter().any(|r| match axis {
                "data_layer" => r.data_layers.contains(&term.id),
                _ => r.contexts.contains(&term.id),
            });
            if !named {
                notes.push(format!("{axis}.{}: no coverage row names it", term.id));
            }
        }
    }

    if !map.es_pending.is_empty() {
        notes.push(format!(
            "the Spanish text in {} awaits a native legal reader",
            map.es_pending.join(", ")
        ));
    }

    let mut todo = Vec::new();
    for instrument in &map.instruments {
        todo.extend(todos(instrument));
    }
    for event in &map.events {
        todo.extend(todos(event));
    }
    for row in &map.rows {
        todo.extend(todos(row));
    }

    (issues, notes, todo)
}

fn todos<M: Meta>(m: &M) -> Vec<String> {
    m.open_items()
        .iter()
        .map(|item| format!("{}: {item}", location(m)))
        .collect()
}
