// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crosswalks from the Nancy taxonomy to external lists (Patch 11), and the check behind
//! `nancy taxonomy crosswalk-check`.
//!
//! Layout under a taxonomy directory (see `docs/crosswalks.md`):
//!
//! ```text
//! <root>/crosswalk/<target>.yaml           mappings, one file per target
//! <root>/crosswalk/targets/<target>.yaml   local copy of the target's list of ids
//! <root>/clause_tags.yaml                  clause tag ids that mappings may start from
//! ```
//!
//! The check is offline: it proves that every referenced id exists in the local copy, not that the
//! local copy matches what the publisher says today. As elsewhere, it never stops at the first
//! problem.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

use serde::de::DeserializeOwned;
use serde::Deserialize;

use super::loader::{load_dir, short_message, LoadedAxis};
use super::model::Status;
use super::validate::{self, is_snake_case, is_valid_source};
use super::Issue;
use crate::cases::validate::{is_full_date, is_http_url};

/// Sub-directory of the taxonomy root that holds the crosswalk files.
pub const CROSSWALK_DIR: &str = "crosswalk";
/// Sub-directory of [`CROSSWALK_DIR`] that holds the local copies of the target lists.
pub const TARGETS_DIR: &str = "targets";
/// File in the taxonomy root that lists the clause tag ids.
pub const TAGS_FILE: &str = "clause_tags.yaml";

/// Case-record fields a mapping may start from, written `case.<field>`. A test keeps this list in
/// agreement with `schemas/case.schema.json`.
pub const CASE_FIELDS: [&str; 13] = [
    "slug",
    "title",
    "jurisdiction",
    "court_or_body",
    "information_level",
    "identifiers",
    "dates",
    "parties",
    "coding",
    "remedy_sought",
    "remedy_outcome",
    "open_questions",
    "sources",
];

/// How a target compares with the Nancy item mapped to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Relation {
    /// Same meaning.
    Exact,
    /// The target is broader than the Nancy item.
    Broader,
    /// Each listed target is narrower than the Nancy item.
    Narrower,
    /// They overlap; neither contains the other.
    Partial,
    /// The target has no counterpart. A valid and useful answer.
    #[serde(rename = "none")]
    NoCounterpart,
}

impl Relation {
    pub const ALL: [Relation; 5] = [
        Relation::Exact,
        Relation::Broader,
        Relation::Narrower,
        Relation::Partial,
        Relation::NoCounterpart,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Relation::Exact => "exact",
            Relation::Broader => "broader",
            Relation::Narrower => "narrower",
            Relation::Partial => "partial",
            Relation::NoCounterpart => "none",
        }
    }
}

/// Whether a target can be mapped at all.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Mapped,
    /// Nothing can be mapped yet, for example because a standard is unpublished.
    Pending,
}

/// Where the local copy of a target list was read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verification {
    /// The publisher's own page or document.
    Primary,
    /// Something else. The list needs checking against the original.
    Secondary,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    /// `axis`, `axis.term`, `case.field` or `tag.id`.
    pub from: Option<String>,
    pub relation: Option<Relation>,
    /// Target ids: `element` or `element/value`. Empty exactly when the relation is `none`.
    #[serde(default)]
    pub to: Vec<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub sources: Vec<String>,
}

/// A Nancy axis that the target cannot express.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extension {
    pub field: Option<String>,
    pub reason: Option<String>,
}

/// One file in `crosswalk/`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Crosswalk {
    /// Must equal the file name without `.yaml`.
    pub target: Option<String>,
    pub title: Option<String>,
    pub state: Option<State>,
    pub status: Option<Status>,
    /// Only for `state: pending`.
    pub pending_reason: Option<String>,
    /// Sources for `pending_reason`.
    #[serde(default)]
    pub sources: Vec<String>,
    #[serde(default)]
    pub mappings: Vec<Mapping>,
    #[serde(default)]
    pub extensions: Vec<Extension>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ElementValue {
    pub id: Option<String>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Element {
    pub id: Option<String>,
    pub name: Option<String>,
    /// Whether the target requires this element.
    #[serde(default)]
    pub mandatory: bool,
    pub url: Option<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub values: Vec<ElementValue>,
}

/// One file in `crosswalk/targets/`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TargetList {
    pub id: Option<String>,
    pub title: Option<String>,
    pub publisher: Option<String>,
    /// The licence the publisher states, or `not stated`.
    pub licence: Option<String>,
    /// Date the source was read, `YYYY-MM-DD`.
    pub retrieved: Option<String>,
    pub verification: Option<Verification>,
    /// Whether the target's definitions were read. Without them no mapping may claim `exact`.
    pub definitions_read: Option<bool>,
    #[serde(default)]
    pub sources: Vec<String>,
    pub note: Option<String>,
    #[serde(default)]
    pub elements: Vec<Element>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClauseTag {
    pub id: Option<String>,
    pub description: Option<String>,
    // Patch 15 wrote the full definitions into the same file. `crate::tagging::definitions` reads
    // and checks them; the crosswalk needs only the ids, so these are accepted and ignored here.
    pub label: Option<serde::de::IgnoredAny>,
    pub definition: Option<serde::de::IgnoredAny>,
    pub boundary: Option<serde::de::IgnoredAny>,
    pub positive_examples: Option<serde::de::IgnoredAny>,
    pub negative_examples: Option<serde::de::IgnoredAny>,
    pub es_review: Option<serde::de::IgnoredAny>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClauseTags {
    pub status: Option<String>,
    #[serde(default)]
    pub tags: Vec<ClauseTag>,
}

/// What one crosswalk file contains, shown after a successful check.
#[derive(Debug, Clone)]
pub struct TargetSummary {
    pub target: String,
    pub state: State,
    pub pending_reason: Option<String>,
    /// Mapping entries per relation.
    pub relations: BTreeMap<Relation, usize>,
    pub extensions: Vec<String>,
    /// Elements in the local target list.
    pub elements: usize,
    /// Mandatory target elements that no mapping (other than `none`) points at.
    pub mandatory_without_source: Vec<String>,
    pub secondary_list: bool,
}

impl TargetSummary {
    pub fn mappings(&self) -> usize {
        self.relations.values().sum()
    }
}

/// Outcome of checking the crosswalks of a taxonomy directory.
#[derive(Debug, Default)]
pub struct Report {
    pub issues: Vec<Issue>,
    /// One entry per crosswalk file that parsed, sorted by file name.
    pub targets: Vec<TargetSummary>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }
}

/// The Nancy ids a mapping may start from.
struct NancyItems {
    axes: Vec<LoadedAxis>,
    tags: BTreeSet<String>,
}

impl NancyItems {
    fn terms_of(&self, axis: &str) -> Option<Vec<(&str, bool)>> {
        let found = self
            .axes
            .iter()
            .find(|a| a.axis.id.as_deref() == Some(axis))?;
        Some(
            found
                .axis
                .terms
                .iter()
                .filter_map(|t| t.id.as_deref().map(|id| (id, t.deprecated)))
                .collect(),
        )
    }

    /// `Err` explains why `from` names nothing.
    fn resolve(&self, from: &str) -> Result<(), String> {
        match from.split_once('.') {
            None => match self.terms_of(from) {
                Some(_) => Ok(()),
                None => Err(format!("`{from}` is not an axis of the taxonomy")),
            },
            Some(("case", field)) if CASE_FIELDS.contains(&field) => Ok(()),
            Some(("case", field)) => Err(format!("`{field}` is not a case-record field")),
            Some(("tag", tag)) if self.tags.contains(tag) => Ok(()),
            Some(("tag", tag)) => Err(format!("`{tag}` is not a clause tag in {TAGS_FILE}")),
            Some((axis, term)) => match self.terms_of(axis) {
                Some(terms) if terms.iter().any(|(id, _)| *id == term) => Ok(()),
                Some(_) => Err(format!("`{term}` is not a term of axis `{axis}`")),
                None => Err(format!("`{axis}` is not an axis of the taxonomy")),
            },
        }
    }
}

/// Check every crosswalk under the taxonomy directory `root` (for example `taxonomy/v0`).
///
/// A taxonomy that does not validate is reported and nothing else is checked.
pub fn check(root: &Path) -> Report {
    let mut report = Report::default();

    let taxonomy = validate::validate_path(root);
    if !taxonomy.is_ok() {
        report.issues = taxonomy.issues;
        return report;
    }

    let mut items = NancyItems {
        axes: load_dir(root).axes,
        tags: BTreeSet::new(),
    };
    items.tags = load_tags(root, &mut report.issues);

    let dir = root.join(CROSSWALK_DIR);
    let files = yaml_files(&dir, CROSSWALK_DIR, Some(TARGETS_DIR), &mut report.issues);
    if files.is_empty() {
        report
            .issues
            .push(Issue::new(CROSSWALK_DIR, "no crosswalk files found"));
    }

    let targets_dir = dir.join(TARGETS_DIR);
    let target_files = if targets_dir.is_dir() {
        yaml_files(&targets_dir, TARGETS_DIR, None, &mut report.issues)
    } else {
        Vec::new()
    };
    for name in &target_files {
        if !files.contains(name) {
            report.issues.push(Issue::new(
                format!("{TARGETS_DIR}/{name}"),
                "target list has no crosswalk file of the same name",
            ));
        }
    }

    for name in &files {
        let stem = name.strip_suffix(".yaml").unwrap_or(name);
        let Some(crosswalk) = read_yaml::<Crosswalk>(&dir.join(name), name, &mut report.issues)
        else {
            continue;
        };
        let list = if target_files.contains(name) {
            let location = format!("{TARGETS_DIR}/{name}");
            read_yaml::<TargetList>(&targets_dir.join(name), &location, &mut report.issues)
        } else {
            if crosswalk.state == Some(State::Mapped) {
                report.issues.push(Issue::new(
                    stem,
                    format!("no local target list at {CROSSWALK_DIR}/{TARGETS_DIR}/{name}"),
                ));
            }
            None
        };
        if let Some(list) = &list {
            check_target_list(list, stem, &mut report.issues);
        }
        if let Some(summary) =
            check_crosswalk(&crosswalk, list.as_ref(), stem, &items, &mut report.issues)
        {
            report.targets.push(summary);
        }
    }
    report
}

/// Names of the `.yaml` files in `dir`, sorted. Anything else is a problem, so that a misnamed
/// file is never silently skipped.
fn yaml_files(
    dir: &Path,
    location: &str,
    allowed_dir: Option<&str>,
    issues: &mut Vec<Issue>,
) -> Vec<String> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            issues.push(Issue::new(location, format!("cannot read folder: {err}")));
            return Vec::new();
        }
    };
    let mut names = Vec::new();
    for entry in entries.filter_map(Result::ok) {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || (Some(name.as_str()) == allowed_dir && entry.path().is_dir()) {
            continue;
        }
        if name.ends_with(".yaml") {
            names.push(name);
        } else {
            issues.push(Issue::new(
                format!("{location}/{name}"),
                "unexpected entry (files here must end in .yaml, so this one would be ignored)",
            ));
        }
    }
    names.sort();
    names
}

fn read_yaml<T: DeserializeOwned>(
    path: &Path,
    location: &str,
    issues: &mut Vec<Issue>,
) -> Option<T> {
    let text = match fs::read_to_string(path) {
        Ok(text) => text,
        Err(err) => {
            issues.push(Issue::new(location, format!("cannot read file: {err}")));
            return None;
        }
    };
    match serde_saphyr::from_str::<T>(&text) {
        Ok(value) => Some(value),
        Err(err) => {
            issues.push(Issue::new(location, short_message(&err.to_string())));
            None
        }
    }
}

/// The clause tag ids. The file may be absent; a mapping that then uses a tag is reported.
fn load_tags(root: &Path, issues: &mut Vec<Issue>) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    let path = root.join(TAGS_FILE);
    if !path.exists() {
        return ids;
    }
    let Some(file) = read_yaml::<ClauseTags>(&path, TAGS_FILE, issues) else {
        return ids;
    };
    if file.status.as_deref() != Some("provisional") && file.status.as_deref() != Some("final") {
        issues.push(Issue::new(
            TAGS_FILE,
            "status must be `provisional` or `final`",
        ));
    }
    for (index, tag) in file.tags.iter().enumerate() {
        let location = format!("{TAGS_FILE}#{}", index + 1);
        if blank(tag.description.as_deref()) {
            issues.push(Issue::new(&location, "description is missing or empty"));
        }
        match tag.id.as_deref() {
            Some(id) if is_snake_case(id) => {
                if !ids.insert(id.to_string()) {
                    issues.push(Issue::new(&location, format!("duplicate id `{id}`")));
                }
            }
            _ => issues.push(Issue::new(&location, "id is missing or not snake_case")),
        }
    }
    ids
}

fn blank(value: Option<&str>) -> bool {
    value.is_none_or(|v| v.trim().is_empty())
}

/// Ids in a target list keep the publisher's style, such as `CL-01`.
fn is_target_id(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn check_sources(issues: &mut Vec<Issue>, location: &str, sources: &[String]) {
    if sources.is_empty() {
        issues.push(Issue::new(location, "no sources"));
    }
    for source in sources {
        if !is_valid_source(source) {
            issues.push(Issue::new(
                location,
                format!(
                    "invalid source `{source}`: expected an http(s) URL, `doi:10.xxxx/...` or \
                     `{}`",
                    validate::AUTHORS_JUDGEMENT
                ),
            ));
        }
    }
}

fn check_target_list(list: &TargetList, stem: &str, issues: &mut Vec<Issue>) {
    let location = format!("{TARGETS_DIR}/{stem}");
    if list.id.as_deref() != Some(stem) {
        issues.push(Issue::new(
            &location,
            format!("id must be `{stem}`, the file name"),
        ));
    }
    for (field, value) in [
        ("title", &list.title),
        ("publisher", &list.publisher),
        ("licence", &list.licence),
    ] {
        if blank(value.as_deref()) {
            issues.push(Issue::new(
                &location,
                format!("{field} is missing or empty"),
            ));
        }
    }
    if !list.retrieved.as_deref().is_some_and(is_full_date) {
        issues.push(Issue::new(
            &location,
            "retrieved must be a date, YYYY-MM-DD",
        ));
    }
    if list.verification.is_none() {
        issues.push(Issue::new(
            &location,
            "verification is missing (expected `primary` or `secondary`)",
        ));
    }
    if list.definitions_read.is_none() {
        issues.push(Issue::new(
            &location,
            "definitions_read is missing (true or false)",
        ));
    }
    check_sources(issues, &location, &list.sources);
    if list.elements.is_empty() {
        issues.push(Issue::new(&location, "target list has no elements"));
    }

    let mut seen = BTreeSet::new();
    for (index, element) in list.elements.iter().enumerate() {
        let at = match element.id.as_deref() {
            Some(id) => format!("{location}.{id}"),
            None => format!("{location}.element#{}", index + 1),
        };
        match element.id.as_deref() {
            Some(id) if is_target_id(id) => {
                if !seen.insert(id) {
                    issues.push(Issue::new(&at, "duplicate element id"));
                }
            }
            _ => issues.push(Issue::new(
                &at,
                "id is missing or has characters other than letters, digits, `_` and `-`",
            )),
        }
        if blank(element.name.as_deref()) {
            issues.push(Issue::new(&at, "name is missing or empty"));
        }
        if element.url.as_deref().is_some_and(|url| !is_http_url(url)) {
            issues.push(Issue::new(&at, "url is not an http(s) URL"));
        }
        let mut values = BTreeSet::new();
        for value in &element.values {
            match value.id.as_deref() {
                Some(id) if is_target_id(id) => {
                    if !values.insert(id) {
                        issues.push(Issue::new(&at, format!("duplicate value id `{id}`")));
                    }
                }
                _ => issues.push(Issue::new(&at, "a value has a missing or malformed id")),
            }
            if blank(value.name.as_deref()) {
                issues.push(Issue::new(&at, "a value has no name"));
            }
        }
    }
}

/// Every id a mapping may point at: `element` and `element/value`.
fn target_ids(list: &TargetList) -> BTreeSet<String> {
    let mut ids = BTreeSet::new();
    for element in &list.elements {
        let Some(id) = element.id.as_deref() else {
            continue;
        };
        ids.insert(id.to_string());
        for value in element.values.iter().filter_map(|v| v.id.as_deref()) {
            ids.insert(format!("{id}/{value}"));
        }
    }
    ids
}

fn check_crosswalk(
    crosswalk: &Crosswalk,
    list: Option<&TargetList>,
    stem: &str,
    items: &NancyItems,
    issues: &mut Vec<Issue>,
) -> Option<TargetSummary> {
    if crosswalk.target.as_deref() != Some(stem) {
        issues.push(Issue::new(
            stem,
            format!("target must be `{stem}`, the file name"),
        ));
    }
    if blank(crosswalk.title.as_deref()) {
        issues.push(Issue::new(stem, "title is missing or empty"));
    }
    if crosswalk.status.is_none() {
        issues.push(Issue::new(
            stem,
            "status is missing (expected `draft` or `reviewed`)",
        ));
    }
    let Some(state) = crosswalk.state else {
        issues.push(Issue::new(
            stem,
            "state is missing (expected `mapped` or `pending`)",
        ));
        return None;
    };

    match state {
        State::Pending => {
            if blank(crosswalk.pending_reason.as_deref()) {
                issues.push(Issue::new(
                    stem,
                    "a pending crosswalk must give a pending_reason",
                ));
            }
            check_sources(issues, stem, &crosswalk.sources);
            if !crosswalk.mappings.is_empty() || !crosswalk.extensions.is_empty() {
                issues.push(Issue::new(
                    stem,
                    "a pending crosswalk cannot have mappings or extensions",
                ));
            }
        }
        State::Mapped => {
            if crosswalk.pending_reason.is_some() || !crosswalk.sources.is_empty() {
                issues.push(Issue::new(
                    stem,
                    "pending_reason and top-level sources belong to pending crosswalks only",
                ));
            }
            if crosswalk.mappings.is_empty() {
                issues.push(Issue::new(stem, "a mapped crosswalk has no mappings"));
            }
            check_mappings(&crosswalk.mappings, list, stem, items, issues);
            check_coverage(crosswalk, stem, items, issues);
        }
    }

    let mut relations = BTreeMap::new();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    for mapping in &crosswalk.mappings {
        let Some(relation) = mapping.relation else {
            continue;
        };
        *relations.entry(relation).or_insert(0) += 1;
        if relation != Relation::NoCounterpart {
            used.extend(
                mapping
                    .to
                    .iter()
                    .map(|to| to.split('/').next().unwrap_or(to)),
            );
        }
    }
    let elements = list.map_or(&[][..], |l| &l.elements[..]);
    Some(TargetSummary {
        target: stem.to_string(),
        state,
        pending_reason: crosswalk.pending_reason.clone(),
        relations,
        extensions: crosswalk
            .extensions
            .iter()
            .filter_map(|e| e.field.clone())
            .collect(),
        elements: elements.len(),
        mandatory_without_source: elements
            .iter()
            .filter(|e| e.mandatory)
            .filter_map(|e| e.id.as_deref())
            .filter(|id| !used.contains(id))
            .map(str::to_string)
            .collect(),
        secondary_list: list.and_then(|l| l.verification) == Some(Verification::Secondary),
    })
}

fn check_mappings(
    mappings: &[Mapping],
    list: Option<&TargetList>,
    stem: &str,
    items: &NancyItems,
    issues: &mut Vec<Issue>,
) {
    let known = list.map(target_ids);
    let definitions_read = list.and_then(|l| l.definitions_read) == Some(true);
    let mut pairs: BTreeSet<(&str, &str)> = BTreeSet::new();
    // For each `from`: (entries, entries that say `none`).
    let mut per_from: BTreeMap<&str, (usize, usize)> = BTreeMap::new();

    for (index, mapping) in mappings.iter().enumerate() {
        let from = mapping.from.as_deref().unwrap_or("");
        let location = if from.is_empty() {
            format!("{stem}.mapping#{}", index + 1)
        } else {
            format!("{stem}.mapping#{} ({from})", index + 1)
        };
        if from.is_empty() {
            issues.push(Issue::new(&location, "missing from"));
        } else if let Err(message) = items.resolve(from) {
            issues.push(Issue::new(&location, message));
        }
        check_sources(issues, &location, &mapping.sources);

        match mapping.relation {
            None => issues.push(Issue::new(
                &location,
                "missing relation (exact, broader, narrower, partial or none)",
            )),
            Some(Relation::NoCounterpart) => {
                if !mapping.to.is_empty() {
                    issues.push(Issue::new(
                        &location,
                        "relation `none` must have an empty `to`",
                    ));
                }
                if blank(mapping.note.as_deref()) {
                    issues.push(Issue::new(
                        &location,
                        "relation `none` needs a note saying why",
                    ));
                }
            }
            Some(relation) => {
                if mapping.to.is_empty() {
                    issues.push(Issue::new(
                        &location,
                        format!("relation `{}` needs a target in `to`", relation.as_str()),
                    ));
                }
                if relation == Relation::Exact {
                    if mapping.to.len() > 1 {
                        issues.push(Issue::new(&location, "relation `exact` takes one target"));
                    }
                    if list.is_some() && !definitions_read {
                        issues.push(Issue::new(
                            &location,
                            "relation `exact` is not allowed while the target list says \
                             definitions_read: false",
                        ));
                    }
                }
            }
        }

        for to in &mapping.to {
            if known.as_ref().is_some_and(|known| !known.contains(to)) {
                issues.push(Issue::new(
                    &location,
                    format!("target id `{to}` is not in {TARGETS_DIR}/{stem}.yaml"),
                ));
            }
            if !pairs.insert((from, to.as_str())) {
                issues.push(Issue::new(
                    &location,
                    format!("`{from}` is mapped to `{to}` more than once"),
                ));
            }
        }

        let counts = per_from.entry(from).or_default();
        counts.0 += 1;
        if mapping.relation == Some(Relation::NoCounterpart) {
            counts.1 += 1;
        }
    }

    for (from, (entries, none)) in per_from {
        if !from.is_empty() && none > 0 && entries > 1 {
            issues.push(Issue::new(
                format!("{stem}.{from}"),
                "a `none` entry must be the only entry for its item",
            ));
        }
    }
}

/// Every axis needs a recorded decision for this target: it is an extension, or it is mapped as a
/// whole, or each of its active terms is mapped. A new term therefore fails the check until
/// someone decides where it goes. Clause tags are all-or-nothing in the same way.
fn check_coverage(crosswalk: &Crosswalk, stem: &str, items: &NancyItems, issues: &mut Vec<Issue>) {
    let mapped: BTreeSet<&str> = crosswalk
        .mappings
        .iter()
        .filter_map(|m| m.from.as_deref())
        .collect();

    let mut extensions = BTreeSet::new();
    for (index, extension) in crosswalk.extensions.iter().enumerate() {
        let location = format!("{stem}.extension#{}", index + 1);
        if blank(extension.reason.as_deref()) {
            issues.push(Issue::new(&location, "an extension needs a reason"));
        }
        match extension.field.as_deref() {
            Some(field) if items.terms_of(field).is_some() => {
                if !extensions.insert(field) {
                    issues.push(Issue::new(
                        &location,
                        format!("`{field}` is listed more than once"),
                    ));
                }
            }
            Some(field) => issues.push(Issue::new(
                &location,
                format!("`{field}` is not an axis of the taxonomy"),
            )),
            None => issues.push(Issue::new(&location, "missing field")),
        }
    }

    for loaded in &items.axes {
        let Some(axis) = loaded.axis.id.as_deref() else {
            continue;
        };
        let prefix = format!("{axis}.");
        let any_term = mapped.iter().any(|from| from.starts_with(&prefix));
        let whole = mapped.contains(axis);
        if extensions.contains(axis) {
            if whole || any_term {
                issues.push(Issue::new(
                    format!("{stem}.{axis}"),
                    "axis is listed as an extension and also mapped; choose one",
                ));
            }
            continue;
        }
        if whole {
            continue;
        }
        if !any_term {
            issues.push(Issue::new(
                format!("{stem}.{axis}"),
                "axis is neither mapped nor listed under extensions",
            ));
            continue;
        }
        for (term, deprecated) in items.terms_of(axis).unwrap_or_default() {
            if !deprecated && !mapped.contains(format!("{prefix}{term}").as_str()) {
                issues.push(Issue::new(
                    format!("{stem}.{axis}.{term}"),
                    "no decision recorded: add a mapping (relation `none` is valid)",
                ));
            }
        }
    }

    if mapped.iter().any(|from| from.starts_with("tag.")) {
        for tag in &items.tags {
            if !mapped.contains(format!("tag.{tag}").as_str()) {
                issues.push(Issue::new(
                    format!("{stem}.tag.{tag}"),
                    "no decision recorded: add a mapping (relation `none` is valid)",
                ));
            }
        }
    }
}
