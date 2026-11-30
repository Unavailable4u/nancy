// SPDX-License-Identifier: AGPL-3.0-or-later
//! Validation rules for the taxonomy.
//!
//! Parsing (see [`super::loader`]) already rejects unknown keys, duplicate YAML keys, wrong types
//! and bad `status` / `es_review` values. This module adds the rules a type system cannot:
//!
//! * ids are snake_case and unique within their axis; an axis id matches its file name
//! * English and Spanish text are present and non-empty
//! * every term has at least one well-formed source
//! * deprecated terms name a replacement that exists and is itself active
//! * a term cannot be signed off in Spanish while a `TODO(es-legal)` marker remains
//! * `VERSION` is `MAJOR.MINOR.PATCH` and `CHANGELOG.md` has an entry for it
//!
//! Every message starts with a location, `axis.term: problem`, so the fix is easy to find.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use super::loader::{load_dir, parse_axis};
use super::model::{Axis, Bilingual, EsReview, Term};
use super::Issue;

/// Marker left in Spanish text where a legal term needs a lawyer or native reviewer.
pub const ES_LEGAL_TODO: &str = "TODO(es-legal)";

/// The literal accepted in `sources` when a definition has no external source.
pub const AUTHORS_JUDGEMENT: &str = "authors' judgement";

/// True for `lowercase_snake_case` ids: starts with a letter; letters, digits and single
/// underscores after that; no trailing underscore. Same rule as the schema's `snake_id` pattern.
pub fn is_snake_case(s: &str) -> bool {
    let mut chars = s.chars();
    if !matches!(chars.next(), Some('a'..='z')) {
        return false;
    }
    let mut previous_underscore = false;
    for c in chars {
        match c {
            'a'..='z' | '0'..='9' => previous_underscore = false,
            '_' if !previous_underscore => previous_underscore = true,
            _ => return false,
        }
    }
    !previous_underscore
}

/// True for an accepted source: an `http(s)` URL, `doi:10.<4-9 digits>/<suffix>`, or exactly
/// [`AUTHORS_JUDGEMENT`]. Same rule as the schema's `source` definition.
pub fn is_valid_source(s: &str) -> bool {
    if s == AUTHORS_JUDGEMENT {
        return true;
    }
    if s.chars().any(char::is_whitespace) {
        return false;
    }
    if let Some(rest) = s
        .strip_prefix("https://")
        .or_else(|| s.strip_prefix("http://"))
    {
        return !rest.is_empty();
    }
    if let Some(rest) = s.strip_prefix("doi:10.") {
        return match rest.split_once('/') {
            Some((registrant, suffix)) => {
                (4..=9).contains(&registrant.len())
                    && registrant.chars().all(|c| c.is_ascii_digit())
                    && !suffix.is_empty()
            }
            None => false,
        };
    }
    false
}

/// True for `MAJOR.MINOR.PATCH` with plain numbers.
pub fn is_semver(s: &str) -> bool {
    let parts: Vec<&str> = s.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// Counts shown after a successful run.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Summary {
    pub version: Option<String>,
    pub axes: usize,
    pub terms: usize,
    pub deprecated: usize,
    /// Terms whose Spanish text still awaits a native reviewer.
    pub es_pending: usize,
    pub es_done: usize,
    /// Spanish fields (labels and definitions) that still contain `TODO(es-legal)`.
    pub es_legal_todos: usize,
}

/// Outcome of validating a taxonomy directory.
#[derive(Debug, Default)]
pub struct Report {
    pub issues: Vec<Issue>,
    pub summary: Summary,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }
}

/// Load and validate the taxonomy at `root` (for example `taxonomy/v0`).
pub fn validate_path(root: &Path) -> Report {
    let loaded = load_dir(root);
    let mut report = Report {
        issues: loaded.issues,
        summary: Summary {
            version: loaded.version.clone(),
            ..Summary::default()
        },
    };

    if let Some(version) = &loaded.version {
        if !is_semver(version) {
            report.issues.push(Issue::new(
                "VERSION",
                format!("`{version}` is not MAJOR.MINOR.PATCH (for example 0.1.0)"),
            ));
        } else if let Some(changelog) = &loaded.changelog {
            let heading = format!("## [{version}]");
            if !changelog
                .lines()
                .any(|line| line.trim_start().starts_with(&heading))
            {
                report.issues.push(Issue::new(
                    "CHANGELOG.md",
                    format!(
                        "no entry for version {version} (expected a heading starting `{heading}`)"
                    ),
                ));
            }
        }
    }

    for loaded_axis in &loaded.axes {
        let stem = loaded_axis.file_stem();
        if let Some(id) = &loaded_axis.axis.id {
            if id != stem {
                report.issues.push(Issue::new(
                    id.as_str(),
                    format!(
                        "id does not match its file name `{}` (rename one so they agree)",
                        loaded_axis.file_name
                    ),
                ));
            }
        }
        report.issues.extend(validate_axis(&loaded_axis.axis, stem));
        tally(&loaded_axis.axis, &mut report.summary);
    }
    report
}

/// Parse and validate a single axis document. A parse failure is returned as one issue located
/// at `input`. Used by tests and handy for editor tooling.
pub fn validate_axis_yaml(yaml: &str) -> Vec<Issue> {
    match parse_axis(yaml) {
        Ok(axis) => validate_axis(&axis, "input"),
        Err(err) => vec![Issue::new("input", err.to_string())],
    }
}

/// Validate one parsed axis. `fallback_name` names the axis in messages when it has no usable id
/// (normally the file stem).
pub fn validate_axis(axis: &Axis, fallback_name: &str) -> Vec<Issue> {
    let mut issues = Vec::new();
    let name = axis
        .id
        .as_deref()
        .filter(|id| !id.trim().is_empty())
        .unwrap_or(fallback_name);

    match axis.id.as_deref() {
        None => issues.push(Issue::new(name, "missing id")),
        Some(id) if !is_snake_case(id) => issues.push(Issue::new(name, bad_id_message(id))),
        Some(_) => {}
    }
    check_bilingual(&mut issues, name, "label", axis.label.as_ref());
    check_bilingual(&mut issues, name, "description", axis.description.as_ref());
    match axis.es_review {
        None => issues.push(Issue::new(name, es_review_missing())),
        Some(EsReview::Done) if axis_has_todo(axis) => {
            issues.push(Issue::new(name, todo_but_done()));
        }
        Some(_) => {}
    }
    if axis.terms.is_empty() {
        issues.push(Issue::new(name, "axis has no terms"));
    }

    // First occurrence of each id, for duplicate and replacement checks.
    let mut first_seen: HashMap<&str, usize> = HashMap::new();
    for (index, term) in axis.terms.iter().enumerate() {
        if let Some(id) = term.id.as_deref() {
            first_seen.entry(id).or_insert(index);
        }
    }
    let mut reported_duplicates: HashSet<&str> = HashSet::new();

    for (index, term) in axis.terms.iter().enumerate() {
        let loc = term_location(name, index, term);

        match term.id.as_deref() {
            None => issues.push(Issue::new(&loc, "missing id")),
            Some(id) if id.trim().is_empty() => issues.push(Issue::new(&loc, "id is empty")),
            Some(id) => {
                if !is_snake_case(id) {
                    issues.push(Issue::new(&loc, bad_id_message(id)));
                }
                let first = first_seen[id];
                if first != index && reported_duplicates.insert(id) {
                    issues.push(Issue::new(
                        &loc,
                        format!(
                            "duplicate id `{id}` (first used by term {}; this is term {})",
                            first + 1,
                            index + 1
                        ),
                    ));
                } else if first != index {
                    issues.push(Issue::new(
                        &loc,
                        format!("duplicate id `{id}` (this is term {})", index + 1),
                    ));
                }
            }
        }

        check_bilingual(&mut issues, &loc, "label", term.label.as_ref());
        check_bilingual(&mut issues, &loc, "definition", term.definition.as_ref());

        if term.status.is_none() {
            issues.push(Issue::new(
                &loc,
                "status is missing (expected `draft` or `reviewed`)",
            ));
        }
        match term.es_review {
            None => issues.push(Issue::new(&loc, es_review_missing())),
            Some(EsReview::Done) if term_has_todo(term) => {
                issues.push(Issue::new(&loc, todo_but_done()));
            }
            Some(_) => {}
        }

        check_sources(&mut issues, &loc, term);
        check_deprecation(&mut issues, &loc, term, axis, &first_seen);
    }
    issues
}

fn term_location(axis: &str, index: usize, term: &Term) -> String {
    match term.id.as_deref().filter(|id| !id.trim().is_empty()) {
        Some(id) => format!("{axis}.{id}"),
        None => format!("{axis}.term#{}", index + 1),
    }
}

fn bad_id_message(id: &str) -> String {
    format!(
        "id `{id}` is not snake_case (use lowercase letters, digits and single underscores, \
         starting with a letter)"
    )
}

fn es_review_missing() -> &'static str {
    "es_review is missing (expected `pending` or `done`)"
}

fn todo_but_done() -> String {
    format!("es_review is `done` but Spanish text still contains {ES_LEGAL_TODO}")
}

fn check_bilingual(issues: &mut Vec<Issue>, loc: &str, what: &str, value: Option<&Bilingual>) {
    let sides = [
        ("English", "en", value.and_then(|b| b.en.as_deref())),
        ("Spanish", "es", value.and_then(|b| b.es.as_deref())),
    ];
    for (language, code, text) in sides {
        match text {
            None => issues.push(Issue::new(
                loc,
                format!("{language} {what} ({code}) is missing"),
            )),
            Some(t) if t.trim().is_empty() => issues.push(Issue::new(
                loc,
                format!("{language} {what} ({code}) is empty"),
            )),
            Some(_) => {}
        }
    }
}

fn check_sources(issues: &mut Vec<Issue>, loc: &str, term: &Term) {
    if term.sources.is_empty() {
        issues.push(Issue::new(
            loc,
            format!(
                "no sources: add a URL, a `doi:10.xxxx/...` identifier or `{AUTHORS_JUDGEMENT}`"
            ),
        ));
    }
    for source in &term.sources {
        if !is_valid_source(source) {
            issues.push(Issue::new(
                loc,
                format!(
                    "invalid source `{source}`: expected an http(s) URL, `doi:10.xxxx/...` or \
                     `{AUTHORS_JUDGEMENT}`"
                ),
            ));
        }
    }
}

fn check_deprecation(
    issues: &mut Vec<Issue>,
    loc: &str,
    term: &Term,
    axis: &Axis,
    first_seen: &HashMap<&str, usize>,
) {
    match (term.deprecated, term.replaced_by.as_deref()) {
        (true, None) => issues.push(Issue::new(
            loc,
            "deprecated term must name its replacement (replaced_by)",
        )),
        (false, Some(_)) => issues.push(Issue::new(
            loc,
            "replaced_by is set but the term is not deprecated",
        )),
        (true, Some(target)) => {
            if Some(target) == term.id.as_deref() {
                issues.push(Issue::new(loc, "replaced_by points to the term itself"));
            } else if let Some(&index) = first_seen.get(target) {
                if axis.terms[index].deprecated {
                    issues.push(Issue::new(
                        loc,
                        format!(
                            "replaced_by `{target}` is itself deprecated; point to its current \
                             replacement"
                        ),
                    ));
                }
            } else {
                issues.push(Issue::new(
                    loc,
                    format!("replaced_by `{target}` is not a term in this axis"),
                ));
            }
        }
        (false, None) => {}
    }
}

fn spanish_strings_of<'a>(
    label: Option<&'a Bilingual>,
    definition: Option<&'a Bilingual>,
) -> Vec<&'a str> {
    [label, definition]
        .into_iter()
        .flatten()
        .filter_map(|b| b.es.as_deref())
        .collect()
}

fn term_has_todo(term: &Term) -> bool {
    spanish_strings_of(term.label.as_ref(), term.definition.as_ref())
        .iter()
        .any(|text| text.contains(ES_LEGAL_TODO))
}

fn axis_has_todo(axis: &Axis) -> bool {
    spanish_strings_of(axis.label.as_ref(), axis.description.as_ref())
        .iter()
        .any(|text| text.contains(ES_LEGAL_TODO))
}

fn tally(axis: &Axis, summary: &mut Summary) {
    summary.axes += 1;
    summary.es_legal_todos += spanish_strings_of(axis.label.as_ref(), axis.description.as_ref())
        .iter()
        .filter(|text| text.contains(ES_LEGAL_TODO))
        .count();
    for term in &axis.terms {
        summary.terms += 1;
        if term.deprecated {
            summary.deprecated += 1;
        }
        match term.es_review {
            Some(EsReview::Pending) => summary.es_pending += 1,
            Some(EsReview::Done) => summary.es_done += 1,
            None => {}
        }
        summary.es_legal_todos += spanish_strings_of(term.label.as_ref(), term.definition.as_ref())
            .iter()
            .filter(|text| text.contains(ES_LEGAL_TODO))
            .count();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_case_accepts_and_rejects() {
        for ok in ["a", "raw_signal", "law_19628", "const_art19_n1", "x1_2_3"] {
            assert!(is_snake_case(ok), "{ok}");
        }
        for bad in [
            "",
            "Raw",
            "raw-signal",
            "raw signal",
            "_x",
            "x_",
            "x__y",
            "1x",
            "ñu",
            "x.y",
        ] {
            assert!(!is_snake_case(bad), "{bad:?}");
        }
    }

    #[test]
    fn sources_accept_urls_dois_and_the_literal() {
        for ok in [
            "https://example.org/a",
            "http://example.org",
            "doi:10.3389/fpsyg.2024.1330439",
            "doi:10.1787/d1a8d965-en",
            "authors' judgement",
        ] {
            assert!(is_valid_source(ok), "{ok}");
        }
        for bad in [
            "",
            "Emotiv petition",
            "https://",
            "https://exa mple.org",
            "doi:10.1/abc",
            "doi:10.3389/",
            "doi:10.3389",
            "10.3389/fpsyg.2024.1330439",
            "ftp://example.org",
            "Authors' judgement",
            "authors’ judgement",
        ] {
            assert!(!is_valid_source(bad), "{bad:?}");
        }
    }

    #[test]
    fn semver_accepts_plain_triples_only() {
        assert!(is_semver("0.1.0"));
        assert!(is_semver("10.20.30"));
        for bad in ["", "0.1", "0.1.0.0", "v0.1.0", "0.1.x", "0..1", "0.1.0-rc1"] {
            assert!(!is_semver(bad), "{bad:?}");
        }
    }
}
