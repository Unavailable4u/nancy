// SPDX-License-Identifier: AGPL-3.0-or-later
//! Validation rules for case files.
//!
//! Parsing (see [`super::loader`]) already rejects unknown keys, duplicate YAML keys, wrong types
//! and bad enum values. This module adds the rules a type system cannot:
//!
//! * the slug is kebab-case and equals the file name; slugs are unique across files
//! * every taxonomy axis is coded, every coded value exists on its axis and is not deprecated
//! * coded values carry a confidence and at least one evidence pointer into a cited source; a
//!   short phrase is at most [`MAX_PHRASE_WORDS`] words
//! * a coding that rests on one secondary source says so (`single_source: true`), and the label
//!   is not used where the evidence has several sources
//! * there are at least two sources, each with a URL and a retrieval date; `sha256` and
//!   `archive_url` are present, either filled in or an explicit `null`
//! * every source is cited somewhere
//! * a case with limited public information lists its open questions; a case with adequate
//!   information has an identifier
//!
//! Every message starts with a location, `case.path: problem`, so the fix is easy to find.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

use super::loader::{load_dir, parse_case, LoadedCase};
use super::model::{Case, CodingEntry, Evidence, InformationLevel, Source, SourceKind};
use crate::taxonomy::loader::{load_dir as load_taxonomy, Loaded as LoadedTaxonomy};
use crate::taxonomy::Issue;

/// The longest phrase an evidence pointer may quote. The dataset points at sources; it does not
/// copy them.
pub const MAX_PHRASE_WORDS: usize = 12;

/// The axes of a loaded taxonomy and their terms, for checking coded values.
#[derive(Debug, Clone, Default)]
pub struct TaxonomyIndex {
    /// In file-name order, which is also the order of the summary.
    pub axes: Vec<AxisIndex>,
}

#[derive(Debug, Clone)]
pub struct AxisIndex {
    pub id: String,
    pub terms: Vec<TermIndex>,
}

#[derive(Debug, Clone)]
pub struct TermIndex {
    pub id: String,
    pub deprecated: bool,
    pub replaced_by: Option<String>,
}

impl TaxonomyIndex {
    /// Build the index from a loaded taxonomy. Axes and terms without an id are skipped; the
    /// taxonomy validator reports them.
    pub fn from_loaded(loaded: &LoadedTaxonomy) -> Self {
        let axes = loaded
            .axes
            .iter()
            .filter_map(|loaded_axis| {
                let id = loaded_axis.axis.id.clone()?;
                let terms = loaded_axis
                    .axis
                    .terms
                    .iter()
                    .filter_map(|term| {
                        Some(TermIndex {
                            id: term.id.clone()?,
                            deprecated: term.deprecated,
                            replaced_by: term.replaced_by.clone(),
                        })
                    })
                    .collect();
                Some(AxisIndex { id, terms })
            })
            .collect();
        Self { axes }
    }

    /// Load the taxonomy at `root`. Problems that stop the taxonomy from loading are returned as
    /// issues located at `taxonomy:<where>`.
    pub fn load(root: &Path) -> (Self, Vec<Issue>) {
        let loaded = load_taxonomy(root);
        let issues = loaded
            .issues
            .iter()
            .map(|issue| {
                Issue::new(
                    format!("taxonomy:{}", issue.location),
                    issue.message.clone(),
                )
            })
            .collect();
        (Self::from_loaded(&loaded), issues)
    }

    fn axis(&self, id: &str) -> Option<&AxisIndex> {
        self.axes.iter().find(|axis| axis.id == id)
    }
}

impl AxisIndex {
    fn term(&self, id: &str) -> Option<&TermIndex> {
        self.terms.iter().find(|term| term.id == id)
    }
}

/// Outcome of validating a case directory.
#[derive(Debug, Default)]
pub struct Report {
    pub issues: Vec<Issue>,
    /// Things worth knowing that do not fail validation (hashes not yet captured, and so on).
    pub notes: Vec<String>,
    /// The cases that parsed, for the summary command.
    pub cases: Vec<LoadedCase>,
    pub taxonomy: TaxonomyIndex,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Load and validate every case in `cases_dir` against the taxonomy at `taxonomy_dir`.
pub fn validate_path(cases_dir: &Path, taxonomy_dir: &Path) -> Report {
    let (taxonomy, mut issues) = TaxonomyIndex::load(taxonomy_dir);
    let loaded = load_dir(cases_dir);
    issues.extend(loaded.issues);

    let mut notes = Vec::new();
    let mut slugs: HashMap<&str, &str> = HashMap::new();
    for loaded_case in &loaded.cases {
        if let Some(slug) = loaded_case.case.slug.as_deref() {
            if let Some(first_file) = slugs.insert(slug, &loaded_case.file_name) {
                issues.push(Issue::new(
                    slug,
                    format!(
                        "duplicate slug (also used by {first_file}; this is {})",
                        loaded_case.file_name
                    ),
                ));
            }
        }
        // With no usable taxonomy every coded value would look wrong; the taxonomy issues above
        // already explain why, so do not pile on.
        if taxonomy.axes.is_empty() {
            continue;
        }
        issues.extend(validate_case(
            &loaded_case.case,
            loaded_case.file_stem(),
            &taxonomy,
        ));
        notes.extend(notes_for(&loaded_case.case, loaded_case.file_stem()));
    }

    Report {
        issues,
        notes,
        cases: loaded.cases,
        taxonomy,
    }
}

/// Parse and validate a single case document. A parse failure is returned as one issue located
/// at `file_stem`. Used by tests and handy for editor tooling.
pub fn validate_case_yaml(yaml: &str, file_stem: &str, taxonomy: &TaxonomyIndex) -> Vec<Issue> {
    match parse_case(yaml) {
        Ok(case) => validate_case(&case, file_stem, taxonomy),
        Err(message) => vec![Issue::new(file_stem, message)],
    }
}

/// True for `lowercase-kebab-case`: letters and digits in groups separated by single hyphens.
/// Same rule as the schema's `slug` definition.
pub fn is_slug(s: &str) -> bool {
    !s.is_empty()
        && s.split('-').all(|part| {
            !part.is_empty()
                && part
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

/// True for `lowercase_snake_case` ids. Same rule as the taxonomy validator.
fn is_snake(s: &str) -> bool {
    crate::taxonomy::validate::is_snake_case(s)
}

/// True for an `http(s)` URL with no whitespace.
pub fn is_http_url(s: &str) -> bool {
    !s.chars().any(char::is_whitespace)
        && s.strip_prefix("https://")
            .or_else(|| s.strip_prefix("http://"))
            .is_some_and(|rest| !rest.is_empty())
}

/// True for 64 lowercase hexadecimal characters.
pub fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

fn days_in_month(year: u32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ => {
            if year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400)) {
                29
            } else {
                28
            }
        }
    }
}

/// True for `YYYY`, `YYYY-MM` or `YYYY-MM-DD` with real month and day numbers.
pub fn is_partial_date(s: &str) -> bool {
    let parts: Vec<&str> = s.split('-').collect();
    let digits = |p: &str, n: usize| p.len() == n && p.chars().all(|c| c.is_ascii_digit());
    match parts.as_slice() {
        [y] => digits(y, 4),
        [y, m] => digits(y, 4) && digits(m, 2) && (1..=12).contains(&m.parse::<u32>().unwrap_or(0)),
        [y, m, d] => {
            if !(digits(y, 4) && digits(m, 2) && digits(d, 2)) {
                return false;
            }
            let (year, month, day) = (
                y.parse::<u32>().unwrap_or(0),
                m.parse::<u32>().unwrap_or(0),
                d.parse::<u32>().unwrap_or(0),
            );
            (1..=12).contains(&month) && (1..=days_in_month(year, month)).contains(&day)
        }
        _ => false,
    }
}

/// True for a full `YYYY-MM-DD` date.
pub fn is_full_date(s: &str) -> bool {
    s.len() == 10 && is_partial_date(s)
}

/// Validate one parsed case. `file_stem` is the file name without `.yaml`; it names the case in
/// messages when it has no usable slug.
pub fn validate_case(case: &Case, file_stem: &str, taxonomy: &TaxonomyIndex) -> Vec<Issue> {
    let mut issues = Vec::new();
    let name = case
        .slug
        .as_deref()
        .filter(|slug| !slug.trim().is_empty())
        .unwrap_or(file_stem);

    match case.slug.as_deref() {
        None => issues.push(Issue::new(name, "missing slug")),
        Some(slug) if !is_slug(slug) => issues.push(Issue::new(
            name,
            format!(
                "slug `{slug}` is not kebab-case (use lowercase letters and digits separated by \
                 single hyphens)"
            ),
        )),
        Some(slug) if slug != file_stem => issues.push(Issue::new(
            name,
            format!(
                "slug does not match its file name `{file_stem}.yaml` (rename one so they agree)"
            ),
        )),
        Some(_) => {}
    }

    check_text(&mut issues, name, "title", case.title.as_deref());
    check_text(
        &mut issues,
        name,
        "court_or_body",
        case.court_or_body.as_deref(),
    );
    check_text(
        &mut issues,
        name,
        "remedy_sought",
        case.remedy_sought.as_deref(),
    );
    check_text(
        &mut issues,
        name,
        "remedy_outcome",
        case.remedy_outcome.as_deref(),
    );
    match case.jurisdiction.as_deref() {
        None => issues.push(Issue::new(
            name,
            "jurisdiction is missing (for example `CL`)",
        )),
        Some(j) if !(j.len() == 2 && j.chars().all(|c| c.is_ascii_uppercase())) => {
            issues.push(Issue::new(
                name,
                format!("jurisdiction `{j}` is not a two-letter country code such as `CL`"),
            ));
        }
        Some(_) => {}
    }
    if case.information_level.is_none() {
        issues.push(Issue::new(
            name,
            "information_level is missing (expected `adequate` or `limited`)",
        ));
    }

    let source_ids = check_sources(&mut issues, name, &case.sources);
    let mut cited: BTreeSet<String> = BTreeSet::new();

    check_identifiers(&mut issues, name, case, &source_ids, &mut cited);
    check_dates(&mut issues, name, case, &source_ids, &mut cited);
    check_parties(&mut issues, name, case);
    check_coding(&mut issues, name, case, taxonomy, &source_ids, &mut cited);

    for (index, question) in case.open_questions.iter().enumerate() {
        if question.trim().is_empty() {
            issues.push(Issue::new(
                name,
                format!("open_questions item {} is empty", index + 1),
            ));
        }
    }
    match case.information_level {
        Some(InformationLevel::Limited) if case.open_questions.is_empty() => {
            issues.push(Issue::new(
                name,
                "information_level is `limited` but open_questions is empty (say what is still open)",
            ));
        }
        Some(InformationLevel::Adequate) if case.identifiers.is_empty() => {
            issues.push(Issue::new(
                name,
                "information_level is `adequate` but there is no identifier (add the rol from a \
                 primary source, or set `limited` and list the open questions)",
            ));
        }
        _ => {}
    }

    for source in &case.sources {
        if let Some(id) = source.id.as_deref() {
            if !id.trim().is_empty() && !cited.contains(id) {
                issues.push(Issue::new(
                    format!("{name}.sources.{id}"),
                    "source is never cited by an identifier, a date or an evidence pointer \
                     (cite it or remove it)",
                ));
            }
        }
    }
    issues
}

fn check_text(issues: &mut Vec<Issue>, loc: &str, field: &str, value: Option<&str>) {
    match value {
        None => issues.push(Issue::new(loc, format!("{field} is missing"))),
        Some(v) if v.trim().is_empty() => {
            issues.push(Issue::new(loc, format!("{field} is empty")));
        }
        Some(_) => {}
    }
}

/// Check the source list and return the usable source ids with their kinds.
fn check_sources<'a>(
    issues: &mut Vec<Issue>,
    name: &str,
    sources: &'a [Source],
) -> HashMap<&'a str, Option<SourceKind>> {
    let mut ids: HashMap<&str, Option<SourceKind>> = HashMap::new();
    if sources.len() < 2 {
        issues.push(Issue::new(
            format!("{name}.sources"),
            format!(
                "at least two sources are required (found {}); a single-source case is not \
                 enough to publish",
                sources.len()
            ),
        ));
    }
    for (index, source) in sources.iter().enumerate() {
        let loc = match source.id.as_deref().filter(|id| !id.trim().is_empty()) {
            Some(id) => format!("{name}.sources.{id}"),
            None => format!("{name}.sources#{}", index + 1),
        };
        match source.id.as_deref() {
            None => issues.push(Issue::new(&loc, "missing id")),
            Some(id) if !is_slug(id) => issues.push(Issue::new(
                &loc,
                format!("id `{id}` is not kebab-case (lowercase letters, digits, hyphens)"),
            )),
            Some(id) => {
                if ids.insert(id, source.kind).is_some() {
                    issues.push(Issue::new(&loc, format!("duplicate source id `{id}`")));
                }
            }
        }
        check_text(issues, &loc, "title", source.title.as_deref());
        if source.kind.is_none() {
            issues.push(Issue::new(
                &loc,
                "kind is missing (expected court, official, company, ngo, academic or news)",
            ));
        }
        match source.url.as_deref() {
            None => issues.push(Issue::new(&loc, "url is missing")),
            Some(url) if !is_http_url(url) => issues.push(Issue::new(
                &loc,
                format!("url `{url}` is not an http(s) URL"),
            )),
            Some(_) => {}
        }
        match source.retrieved.as_deref() {
            None => issues.push(Issue::new(
                &loc,
                "retrieved is missing (the date you read the page, YYYY-MM-DD)",
            )),
            Some(date) if !is_full_date(date) => issues.push(Issue::new(
                &loc,
                format!("retrieved `{date}` is not a date in YYYY-MM-DD form"),
            )),
            Some(_) => {}
        }
        match &source.sha256 {
            None => issues.push(Issue::new(
                &loc,
                "sha256 key is missing (write `sha256: null` until the hash is captured)",
            )),
            Some(Some(hash)) if !is_sha256_hex(hash) => issues.push(Issue::new(
                &loc,
                "sha256 must be 64 lowercase hexadecimal characters, or null if not yet captured",
            )),
            Some(_) => {}
        }
        match &source.archive_url {
            None => issues.push(Issue::new(
                &loc,
                "archive_url key is missing (write `archive_url: null` if there is no snapshot)",
            )),
            Some(Some(url)) if !is_http_url(url) => issues.push(Issue::new(
                &loc,
                format!("archive_url `{url}` is not an http(s) URL"),
            )),
            Some(_) => {}
        }
    }
    ids
}

fn check_source_ref(
    issues: &mut Vec<Issue>,
    loc: &str,
    what: &str,
    source: Option<&str>,
    source_ids: &HashMap<&str, Option<SourceKind>>,
    cited: &mut BTreeSet<String>,
) {
    match source {
        None => issues.push(Issue::new(loc, format!("{what}: source is missing"))),
        Some(id) if !source_ids.contains_key(id) => issues.push(Issue::new(
            loc,
            format!("{what}: source `{id}` is not in this case's sources"),
        )),
        Some(id) => {
            cited.insert(id.to_string());
        }
    }
}

fn check_identifiers(
    issues: &mut Vec<Issue>,
    name: &str,
    case: &Case,
    source_ids: &HashMap<&str, Option<SourceKind>>,
    cited: &mut BTreeSet<String>,
) {
    let loc = format!("{name}.identifiers");
    for (index, identifier) in case.identifiers.iter().enumerate() {
        let what = format!("identifier {}", index + 1);
        if identifier.kind.is_none() {
            issues.push(Issue::new(
                &loc,
                format!("{what}: type is missing (expected rol, first_instance_rol or other)"),
            ));
        }
        match identifier.value.as_deref() {
            None => issues.push(Issue::new(&loc, format!("{what}: value is missing"))),
            Some(v) if v.trim().is_empty() => {
                issues.push(Issue::new(&loc, format!("{what}: value is empty")));
            }
            Some(_) => {}
        }
        check_source_ref(
            issues,
            &loc,
            &what,
            identifier.source.as_deref(),
            source_ids,
            cited,
        );
    }
}

fn check_dates(
    issues: &mut Vec<Issue>,
    name: &str,
    case: &Case,
    source_ids: &HashMap<&str, Option<SourceKind>>,
    cited: &mut BTreeSet<String>,
) {
    let loc = format!("{name}.dates");
    let Some(dates) = &case.dates else {
        issues.push(Issue::new(
            &loc,
            "dates is missing (filed and decided, or `unknown`)",
        ));
        return;
    };
    for (field, value) in [("filed", &dates.filed), ("decided", &dates.decided)] {
        match value.as_deref() {
            None => issues.push(Issue::new(
                &loc,
                format!("{field} is missing (a date, or `unknown`)"),
            )),
            Some(v) if v != "unknown" && !is_partial_date(v) => issues.push(Issue::new(
                &loc,
                format!("{field} `{v}` is not YYYY, YYYY-MM, YYYY-MM-DD or `unknown`"),
            )),
            Some(_) => {}
        }
    }
    for (index, other) in dates.other.iter().enumerate() {
        let what = format!("other date {}", index + 1);
        match other.label.as_deref() {
            None => issues.push(Issue::new(&loc, format!("{what}: label is missing"))),
            Some(label) if !is_snake(label) => issues.push(Issue::new(
                &loc,
                format!("{what}: label `{label}` is not snake_case"),
            )),
            Some(_) => {}
        }
        match other.date.as_deref() {
            None => issues.push(Issue::new(&loc, format!("{what}: date is missing"))),
            Some(v) if v != "unknown" && !is_partial_date(v) => issues.push(Issue::new(
                &loc,
                format!("{what}: `{v}` is not YYYY, YYYY-MM, YYYY-MM-DD or `unknown`"),
            )),
            Some(_) => {}
        }
        check_source_ref(
            issues,
            &loc,
            &what,
            other.source.as_deref(),
            source_ids,
            cited,
        );
    }
}

fn check_parties(issues: &mut Vec<Issue>, name: &str, case: &Case) {
    let loc = format!("{name}.parties");
    for (index, party) in case.parties.iter().enumerate() {
        match party.name.as_deref() {
            None => issues.push(Issue::new(
                &loc,
                format!("party {}: name is missing", index + 1),
            )),
            Some(v) if v.trim().is_empty() => {
                issues.push(Issue::new(
                    &loc,
                    format!("party {}: name is empty", index + 1),
                ));
            }
            Some(_) => {}
        }
        if party.role.is_none() {
            issues.push(Issue::new(
                &loc,
                format!(
                    "party {}: role is missing (expected claimant, respondent, authority or other)",
                    index + 1
                ),
            ));
        }
    }
}

fn check_coding(
    issues: &mut Vec<Issue>,
    name: &str,
    case: &Case,
    taxonomy: &TaxonomyIndex,
    source_ids: &HashMap<&str, Option<SourceKind>>,
    cited: &mut BTreeSet<String>,
) {
    for axis_id in case.coding.keys() {
        if taxonomy.axis(axis_id).is_none() {
            issues.push(Issue::new(
                format!("{name}.coding.{axis_id}"),
                "not an axis of the taxonomy",
            ));
        }
    }
    for axis in &taxonomy.axes {
        let loc = format!("{name}.coding.{}", axis.id);
        match case.coding.get(&axis.id) {
            None => issues.push(Issue::new(
                &loc,
                "axis is not coded (code it, or write `values: []` with a `note` saying the \
                 record is silent)",
            )),
            Some(entry) => check_entry(issues, &loc, entry, axis, source_ids, cited),
        }
    }
}

fn check_entry(
    issues: &mut Vec<Issue>,
    loc: &str,
    entry: &CodingEntry,
    axis: &AxisIndex,
    source_ids: &HashMap<&str, Option<SourceKind>>,
    cited: &mut BTreeSet<String>,
) {
    let Some(values) = entry.values.as_deref() else {
        issues.push(Issue::new(
            loc,
            "values is missing (a list of term ids, possibly empty)",
        ));
        return;
    };

    let mut seen: HashSet<&str> = HashSet::new();
    for value in values {
        if !seen.insert(value) {
            issues.push(Issue::new(loc, format!("value `{value}` is listed twice")));
            continue;
        }
        match axis.term(value) {
            None => issues.push(Issue::new(
                loc,
                format!("`{value}` is not a term on axis `{}`", axis.id),
            )),
            Some(term) if term.deprecated => {
                let hint = term
                    .replaced_by
                    .as_deref()
                    .map_or(String::new(), |r| format!("; use `{r}`"));
                issues.push(Issue::new(loc, format!("`{value}` is deprecated{hint}")));
            }
            Some(_) => {}
        }
    }

    if let Some(note) = entry.note.as_deref() {
        if note.trim().is_empty() {
            issues.push(Issue::new(loc, "note is empty"));
        }
    }

    if values.is_empty() {
        if entry.note.as_deref().is_none_or(|n| n.trim().is_empty()) {
            issues.push(Issue::new(
                loc,
                "values is empty: add a `note` saying why the record does not support a value",
            ));
        }
        return;
    }

    if entry.confidence.is_none() {
        issues.push(Issue::new(
            loc,
            "confidence is missing (expected high, medium or low)",
        ));
    }
    if entry.evidence.is_empty() {
        issues.push(Issue::new(
            loc,
            "no evidence: add a pointer to a source and a page or heading",
        ));
    }

    let mut evidence_sources: BTreeSet<&str> = BTreeSet::new();
    for (index, evidence) in entry.evidence.iter().enumerate() {
        check_evidence(
            issues,
            loc,
            index + 1,
            evidence,
            source_ids,
            cited,
            &mut evidence_sources,
        );
    }
    check_single_source(issues, loc, entry, &evidence_sources, source_ids);
}

fn check_evidence<'a>(
    issues: &mut Vec<Issue>,
    loc: &str,
    number: usize,
    evidence: &'a Evidence,
    source_ids: &HashMap<&str, Option<SourceKind>>,
    cited: &mut BTreeSet<String>,
    evidence_sources: &mut BTreeSet<&'a str>,
) {
    let what = format!("evidence {number}");
    check_source_ref(
        issues,
        loc,
        &what,
        evidence.source.as_deref(),
        source_ids,
        cited,
    );
    if let Some(source) = evidence.source.as_deref() {
        evidence_sources.insert(source);
    }
    match evidence.location.as_deref() {
        None => issues.push(Issue::new(
            loc,
            format!("{what}: location is missing (a page, considerando or heading)"),
        )),
        Some(v) if v.trim().is_empty() => {
            issues.push(Issue::new(loc, format!("{what}: location is empty")));
        }
        Some(_) => {}
    }
    if let Some(phrase) = evidence.phrase.as_deref() {
        let words = phrase.split_whitespace().count();
        if words == 0 {
            issues.push(Issue::new(loc, format!("{what}: phrase is empty")));
        } else if words > MAX_PHRASE_WORDS {
            issues.push(Issue::new(
                loc,
                format!(
                    "{what}: phrase has {words} words; keep it to {MAX_PHRASE_WORDS} or fewer \
                     and point to the location instead"
                ),
            ));
        }
    }
}

/// The single-source label must match the evidence: required when one secondary source is all
/// there is, wrong when several sources are cited.
fn check_single_source(
    issues: &mut Vec<Issue>,
    loc: &str,
    entry: &CodingEntry,
    evidence_sources: &BTreeSet<&str>,
    source_ids: &HashMap<&str, Option<SourceKind>>,
) {
    let labelled = entry.single_source == Some(true);
    if labelled && evidence_sources.len() != 1 {
        issues.push(Issue::new(
            loc,
            format!(
                "single_source is true but the evidence cites {} sources",
                evidence_sources.len()
            ),
        ));
    }
    if !labelled && evidence_sources.len() == 1 {
        let only = evidence_sources.iter().next().copied().unwrap_or_default();
        if let Some(Some(kind)) = source_ids.get(only) {
            if !kind.is_primary() {
                issues.push(Issue::new(
                    loc,
                    format!(
                        "rests on one secondary source (`{only}`): set `single_source: true` or \
                         add another source"
                    ),
                ));
            }
        }
    }
}

/// Non-failing observations about one case.
fn notes_for(case: &Case, file_stem: &str) -> Vec<String> {
    let name = case.slug.as_deref().unwrap_or(file_stem);
    let total = case.sources.len();
    let no_hash = case
        .sources
        .iter()
        .filter(|s| matches!(s.sha256, Some(None)))
        .count();
    let no_archive = case
        .sources
        .iter()
        .filter(|s| matches!(s.archive_url, Some(None)))
        .count();
    let single = case
        .coding
        .values()
        .filter(|entry| entry.single_source == Some(true))
        .count();
    let mut notes = Vec::new();
    if no_hash > 0 {
        notes.push(format!(
            "{name}: {no_hash} of {total} sources have no sha256 yet (scripts/hash-source.sh)"
        ));
    }
    if no_archive > 0 {
        notes.push(format!(
            "{name}: {no_archive} of {total} sources have no archive_url yet"
        ));
    }
    if single > 0 {
        notes.push(format!(
            "{name}: {single} coded axes rest on a single secondary source"
        ));
    }
    if case.information_level == Some(InformationLevel::Limited) {
        notes.push(format!("{name}: limited public information"));
    }
    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slug_accepts_and_rejects() {
        for ok in ["a", "emotiv-insight", "case-2023-x1"] {
            assert!(is_slug(ok), "{ok}");
        }
        for bad in ["", "-a", "a-", "a--b", "A", "a_b", "a b", "ñ"] {
            assert!(!is_slug(bad), "{bad:?}");
        }
    }

    #[test]
    fn dates_accept_real_calendar_days_only() {
        for ok in ["2023", "2023-08", "2023-08-09", "2024-02-29"] {
            assert!(is_partial_date(ok), "{ok}");
        }
        for bad in [
            "",
            "23",
            "2023-8",
            "2023-13",
            "2023-00",
            "2023-02-29",
            "2023-04-31",
            "2023-08-9",
            "2023/08/09",
            "unknown",
        ] {
            assert!(!is_partial_date(bad), "{bad:?}");
        }
        assert!(is_full_date("2026-11-30"));
        assert!(!is_full_date("2026-11"));
    }

    #[test]
    fn sha256_is_lowercase_hex_of_64_chars() {
        assert!(is_sha256_hex(&"a".repeat(64)));
        assert!(!is_sha256_hex(&"A".repeat(64)));
        assert!(!is_sha256_hex(&"a".repeat(63)));
        assert!(!is_sha256_hex(&"g".repeat(64)));
    }

    #[test]
    fn urls_need_a_scheme_and_no_spaces() {
        assert!(is_http_url("https://example.org/a"));
        assert!(!is_http_url("example.org"));
        assert!(!is_http_url("https://"));
        assert!(!is_http_url("https://exa mple.org"));
        assert!(!is_http_url("ftp://example.org"));
    }
}
