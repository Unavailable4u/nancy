// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests for the case loader, validator, summary and the `nancy cases` commands.
//!
//! The first group triggers each failure rule once (and checks that a valid minimal case passes).
//! The later groups check the shipped `cases/public`, keep `schemas/case.schema.json` and the Rust
//! validator in agreement, count values on a fixture, and run the compiled binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nancy::cases::summary::summarize;
use nancy::cases::validate::{validate_case_yaml, validate_path, TaxonomyIndex};
use nancy::taxonomy::Issue;

// ---------------------------------------------------------------- helpers

const AXES: [(&str, &str); 10] = [
    ("data_layer", "raw_signal"),
    ("permanence", "functional"),
    ("context", "consumer_recreational"),
    ("affected_group", "adult_consumer"),
    ("right_affected", "data_protection"),
    ("harm_type", "surveillance"),
    ("harm_status", "potential"),
    ("consent_quality", "unclear"),
    ("regime", "law_19628"),
    ("remedy_status", "none_sought"),
];

const SOURCES: &str = r#"sources:
  - id: src-a
    title: "A court page"
    kind: court
    url: "https://example.org/a"
    retrieved: "2026-11-30"
    sha256: null
    archive_url: null
  - id: src-b
    title: "A news page"
    kind: news
    url: "https://example.org/b"
    retrieved: "2026-11-30"
    sha256: null
    archive_url: null
"#;

/// One coded axis citing the court source.
fn entry(axis: &str, value: &str) -> String {
    format!(
        r#"  {axis}:
    values: [{value}]
    confidence: high
    evidence:
      - source: src-a
        location: "p. 1"
"#
    )
}

/// A case with the given axes coded, and everything else valid.
fn case_with(slug: &str, axes: &[(&str, &str)]) -> String {
    let coding: String = axes.iter().map(|(a, v)| entry(a, v)).collect();
    format!(
        r#"slug: {slug}
title: "Demo case"
jurisdiction: CL
court_or_body: "A court"
information_level: adequate
identifiers:
  - type: rol
    value: "1-2023"
    source: src-b
dates:
  filed: unknown
  decided: "2023-08-09"
parties:
  - name: Demo Corp
    role: respondent
coding:
{coding}remedy_sought: "Something was sought."
remedy_outcome: "Something was decided."
open_questions: []
{SOURCES}"#
    )
}

fn valid_case() -> String {
    case_with("demo-case", &AXES)
}

/// Replace `from` with `to`, failing loudly if `from` is not there (so a typo in a test cannot
/// make it pass for the wrong reason).
fn replace_once(yaml: &str, from: &str, to: &str) -> String {
    assert!(yaml.contains(from), "fixture does not contain {from:?}");
    yaml.replacen(from, to, 1)
}

fn taxonomy() -> TaxonomyIndex {
    let (index, issues) = TaxonomyIndex::load(&repo_taxonomy());
    assert!(issues.is_empty(), "taxonomy did not load: {issues:?}");
    index
}

fn check(yaml: &str) -> Vec<Issue> {
    validate_case_yaml(yaml, "demo-case", &taxonomy())
}

/// True if some issue is at `location` and its message contains `needle`.
fn has(issues: &[Issue], location: &str, needle: &str) -> bool {
    issues
        .iter()
        .any(|i| i.location == location && i.message.contains(needle))
}

fn show(issues: &[Issue]) -> String {
    issues
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn repo_taxonomy() -> PathBuf {
    repo_root().join("taxonomy/v0")
}

fn repo_cases() -> PathBuf {
    repo_root().join("cases/public")
}

// ------------------------------------------------- one test per failure rule

#[test]
fn valid_minimal_case_passes() {
    let issues = check(&valid_case());
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn unknown_taxonomy_id_fails() {
    let yaml = replace_once(
        &valid_case(),
        "values: [raw_signal]",
        "values: [raw_signall]",
    );
    let issues = check(&yaml);
    assert!(
        has(
            &issues,
            "demo-case.coding.data_layer",
            "`raw_signall` is not a term on axis `data_layer`"
        ),
        "{}",
        show(&issues)
    );
}

#[test]
fn a_term_from_another_axis_fails() {
    let yaml = replace_once(
        &valid_case(),
        "values: [raw_signal]",
        "values: [functional]",
    );
    let issues = check(&yaml);
    assert!(
        has(&issues, "demo-case.coding.data_layer", "not a term on axis"),
        "{}",
        show(&issues)
    );
}

#[test]
fn deprecated_term_fails_and_names_the_replacement() {
    let mut index = taxonomy();
    let axis = index
        .axes
        .iter_mut()
        .find(|a| a.id == "data_layer")
        .unwrap();
    let term = axis
        .terms
        .iter_mut()
        .find(|t| t.id == "raw_signal")
        .unwrap();
    term.deprecated = true;
    term.replaced_by = Some("derived_metric".into());
    let issues = validate_case_yaml(&valid_case(), "demo-case", &index);
    assert!(
        has(
            &issues,
            "demo-case.coding.data_layer",
            "`raw_signal` is deprecated; use `derived_metric`"
        ),
        "{}",
        show(&issues)
    );
}

#[test]
fn unknown_axis_fails() {
    let yaml = replace_once(
        &valid_case(),
        "remedy_sought:",
        &format!("{}remedy_sought:", entry("made_up_axis", "x")),
    );
    let issues = check(&yaml);
    assert!(
        has(
            &issues,
            "demo-case.coding.made_up_axis",
            "not an axis of the taxonomy"
        ),
        "{}",
        show(&issues)
    );
}

#[test]
fn uncoded_axis_fails() {
    let axes: Vec<_> = AXES
        .iter()
        .copied()
        .filter(|(a, _)| *a != "permanence")
        .collect();
    let issues = check(&case_with("demo-case", &axes));
    assert!(
        has(&issues, "demo-case.coding.permanence", "axis is not coded"),
        "{}",
        show(&issues)
    );
}

#[test]
fn duplicate_value_fails() {
    let yaml = replace_once(
        &valid_case(),
        "values: [raw_signal]",
        "values: [raw_signal, raw_signal]",
    );
    assert!(has(
        &check(&yaml),
        "demo-case.coding.data_layer",
        "listed twice"
    ));
}

#[test]
fn missing_sources_fail() {
    // Fewer than two sources.
    let one = valid_case()
        .split("  - id: src-b")
        .next()
        .unwrap()
        .to_string();
    let issues = check(&one);
    assert!(
        has(&issues, "demo-case.sources", "at least two sources"),
        "{}",
        show(&issues)
    );
    // No sources at all.
    let none = valid_case().split("sources:").next().unwrap().to_string() + "sources: []\n";
    let issues = check(&none);
    assert!(
        has(&issues, "demo-case.sources", "at least two sources"),
        "{}",
        show(&issues)
    );
}

#[test]
fn evidence_pointing_at_an_unknown_source_fails() {
    let yaml = replace_once(
        &valid_case(),
        "source: src-a\n        location: \"p. 1\"",
        "source: src-zzz\n        location: \"p. 1\"",
    );
    let issues = check(&yaml);
    assert!(
        has(
            &issues,
            "demo-case.coding.data_layer",
            "source `src-zzz` is not in this case's sources"
        ),
        "{}",
        show(&issues)
    );
}

#[test]
fn identifier_and_date_sources_must_exist() {
    let yaml = replace_once(&valid_case(), "source: src-b", "source: src-zzz");
    assert!(has(&check(&yaml), "demo-case.identifiers", "src-zzz"));
    let yaml = replace_once(
        &valid_case(),
        "  decided: \"2023-08-09\"\n",
        "  decided: \"2023-08-09\"\n  other:\n    - label: appeal\n      date: \"2023-05-24\"\n      source: src-zzz\n",
    );
    assert!(has(&check(&yaml), "demo-case.dates", "src-zzz"));
}

#[test]
fn source_without_retrieval_date_fails() {
    let yaml = replace_once(&valid_case(), "    retrieved: \"2026-11-30\"\n", "");
    let issues = check(&yaml);
    assert!(
        has(&issues, "demo-case.sources.src-a", "retrieved is missing"),
        "{}",
        show(&issues)
    );
}

#[test]
fn source_with_a_bad_date_or_url_fails() {
    let yaml = replace_once(
        &valid_case(),
        "retrieved: \"2026-11-30\"",
        "retrieved: \"2026-02-30\"",
    );
    assert!(has(&check(&yaml), "demo-case.sources.src-a", "not a date"));
    let yaml = replace_once(
        &valid_case(),
        "url: \"https://example.org/a\"",
        "url: \"example.org/a\"",
    );
    assert!(has(
        &check(&yaml),
        "demo-case.sources.src-a",
        "not an http(s) URL"
    ));
}

#[test]
fn sha256_must_be_present_and_well_formed() {
    // Absent key.
    let yaml = replace_once(&valid_case(), "    sha256: null\n", "");
    assert!(has(
        &check(&yaml),
        "demo-case.sources.src-a",
        "sha256 key is missing"
    ));
    // Wrong shape.
    let yaml = replace_once(&valid_case(), "sha256: null", "sha256: \"abc\"");
    assert!(has(
        &check(&yaml),
        "demo-case.sources.src-a",
        "64 lowercase hexadecimal"
    ));
    // A real-looking hash passes.
    let hash = "a".repeat(64);
    let yaml = replace_once(
        &valid_case(),
        "sha256: null",
        &format!("sha256: \"{hash}\""),
    );
    let issues = check(&yaml);
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn archive_url_must_be_present_and_a_url() {
    let yaml = replace_once(&valid_case(), "    archive_url: null\n", "");
    assert!(has(
        &check(&yaml),
        "demo-case.sources.src-a",
        "archive_url key is missing"
    ));
    let yaml = replace_once(
        &valid_case(),
        "archive_url: null",
        "archive_url: \"web.archive.org/x\"",
    );
    assert!(has(&check(&yaml), "demo-case.sources.src-a", "archive_url"));
    let yaml = replace_once(
        &valid_case(),
        "archive_url: null",
        "archive_url: \"https://web.archive.org/web/2026/https://example.org/a\"",
    );
    let issues = check(&yaml);
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn duplicate_and_unused_sources_fail() {
    let yaml = replace_once(&valid_case(), "id: src-b", "id: src-a");
    assert!(has(
        &check(&yaml),
        "demo-case.sources.src-a",
        "duplicate source id"
    ));

    let yaml = replace_once(&valid_case(), "source: src-b", "source: src-a");
    let issues = check(&yaml);
    assert!(
        has(&issues, "demo-case.sources.src-b", "never cited"),
        "{}",
        show(&issues)
    );
}

#[test]
fn coded_value_needs_confidence_and_evidence() {
    let yaml = replace_once(&valid_case(), "    confidence: high\n    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence", "    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence");
    assert!(has(
        &check(&yaml),
        "demo-case.coding.data_layer",
        "confidence is missing"
    ));

    let yaml = replace_once(
        &valid_case(),
        "    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence",
        "  permanence",
    );
    assert!(has(
        &check(&yaml),
        "demo-case.coding.data_layer",
        "no evidence"
    ));

    let yaml = replace_once(
        &valid_case(),
        "      - source: src-a\n        location: \"p. 1\"\n  permanence",
        "      - source: src-a\n  permanence",
    );
    assert!(has(
        &check(&yaml),
        "demo-case.coding.data_layer",
        "location is missing"
    ));
}

#[test]
fn empty_values_need_a_note_and_then_pass() {
    let block = "  data_layer:\n    values: []\n";
    let without = valid_case().replacen(&entry("data_layer", "raw_signal"), block, 1);
    assert!(has(
        &check(&without),
        "demo-case.coding.data_layer",
        "add a `note`"
    ));

    let with = valid_case().replacen(
        &entry("data_layer", "raw_signal"),
        &format!("{block}    note: \"The record is silent.\"\n"),
        1,
    );
    let issues = check(&with);
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn long_evidence_phrase_fails() {
    let long = "one two three four five six seven eight nine ten eleven twelve thirteen";
    let yaml = replace_once(
        &valid_case(),
        "        location: \"p. 1\"\n  permanence",
        &format!("        location: \"p. 1\"\n        phrase: \"{long}\"\n  permanence"),
    );
    assert!(has(
        &check(&yaml),
        "demo-case.coding.data_layer",
        "phrase has 13 words"
    ));

    let ok = "one two three four five six seven eight nine ten eleven twelve";
    let yaml = replace_once(
        &valid_case(),
        "        location: \"p. 1\"\n  permanence",
        &format!("        location: \"p. 1\"\n        phrase: \"{ok}\"\n  permanence"),
    );
    let issues = check(&yaml);
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn single_secondary_source_must_be_labelled() {
    // Point one axis only at the news source and leave the label off.
    let yaml = replace_once(
        &valid_case(),
        "      - source: src-a\n        location: \"p. 1\"\n  permanence",
        "      - source: src-b\n        location: \"p. 1\"\n  permanence",
    );
    let issues = check(&yaml);
    assert!(
        has(
            &issues,
            "demo-case.coding.data_layer",
            "set `single_source: true`"
        ),
        "{}",
        show(&issues)
    );

    // With the label it passes.
    let labelled = replace_once(
        &yaml,
        "    confidence: high\n    evidence:\n      - source: src-b",
        "    confidence: high\n    single_source: true\n    evidence:\n      - source: src-b",
    );
    let issues = check(&labelled);
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn single_source_label_with_several_sources_fails() {
    let yaml = replace_once(
        &valid_case(),
        "    confidence: high\n    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence",
        "    confidence: high\n    single_source: true\n    evidence:\n      - source: src-a\n        location: \"p. 1\"\n      - source: src-b\n        location: \"p. 2\"\n  permanence",
    );
    assert!(has(
        &check(&yaml),
        "demo-case.coding.data_layer",
        "cites 2 sources"
    ));
}

#[test]
fn one_primary_source_needs_no_label() {
    // The fixture's axes all cite only the court source, and it passes.
    assert!(check(&valid_case()).is_empty());
}

#[test]
fn limited_information_needs_open_questions() {
    let yaml = replace_once(
        &valid_case(),
        "information_level: adequate",
        "information_level: limited",
    );
    assert!(has(&check(&yaml), "demo-case", "open_questions is empty"));

    let yaml = replace_once(
        &yaml,
        "open_questions: []",
        "open_questions:\n  - \"Was the order complied with?\"",
    );
    let issues = check(&yaml);
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn adequate_information_needs_an_identifier() {
    let yaml = replace_once(
        &valid_case(),
        "identifiers:\n  - type: rol\n    value: \"1-2023\"\n    source: src-b\n",
        "identifiers: []\n",
    );
    let issues = check(&yaml);
    assert!(
        has(&issues, "demo-case", "there is no identifier"),
        "{}",
        show(&issues)
    );
}

#[test]
fn slug_must_be_kebab_case_and_match_the_file() {
    let issues = validate_case_yaml(&case_with("Demo_Case", &AXES), "Demo_Case", &taxonomy());
    assert!(
        has(&issues, "Demo_Case", "not kebab-case"),
        "{}",
        show(&issues)
    );

    let issues = validate_case_yaml(&valid_case(), "other-name", &taxonomy());
    assert!(
        has(&issues, "demo-case", "does not match its file name"),
        "{}",
        show(&issues)
    );
}

#[test]
fn bad_dates_and_jurisdiction_fail() {
    let yaml = replace_once(
        &valid_case(),
        "decided: \"2023-08-09\"",
        "decided: \"2023-13-09\"",
    );
    assert!(has(
        &check(&yaml),
        "demo-case.dates",
        "decided `2023-13-09`"
    ));
    let yaml = replace_once(&valid_case(), "filed: unknown", "filed: soon");
    assert!(has(&check(&yaml), "demo-case.dates", "filed `soon`"));
    let yaml = replace_once(&valid_case(), "jurisdiction: CL", "jurisdiction: Chile");
    assert!(has(&check(&yaml), "demo-case", "two-letter country code"));
}

#[test]
fn partial_dates_and_unknown_are_accepted() {
    let yaml = replace_once(
        &valid_case(),
        "decided: \"2023-08-09\"",
        "decided: \"2023-08\"",
    );
    assert!(check(&yaml).is_empty());
    let yaml = replace_once(&valid_case(), "decided: \"2023-08-09\"", "decided: unknown");
    assert!(check(&yaml).is_empty());
}

#[test]
fn missing_required_text_fields_fail() {
    for field in ["title", "court_or_body", "remedy_sought", "remedy_outcome"] {
        let yaml: String = valid_case()
            .lines()
            .filter(|line| !line.starts_with(&format!("{field}:")))
            .collect::<Vec<_>>()
            .join("\n");
        let issues = check(&yaml);
        assert!(
            has(&issues, "demo-case", &format!("{field} is missing")),
            "{field}: {}",
            show(&issues)
        );
    }
}

#[test]
fn unknown_key_is_a_parse_error_with_a_position() {
    let yaml = replace_once(&valid_case(), "title:", "titel:");
    let issues = check(&yaml);
    assert_eq!(issues.len(), 1, "{}", show(&issues));
    assert!(
        issues[0].message.contains("unknown field `titel`"),
        "{}",
        show(&issues)
    );
    assert!(issues[0].message.starts_with("line "), "{}", show(&issues));
}

#[test]
fn bad_enum_values_are_parse_errors() {
    let yaml = replace_once(&valid_case(), "confidence: high", "confidence: certain");
    assert!(!check(&yaml).is_empty());
    let yaml = replace_once(&valid_case(), "kind: court", "kind: blog");
    assert!(!check(&yaml).is_empty());
}

// ------------------------------------------------------------ directory level

fn write_dir(files: &[(&str, String)]) -> tempfile::TempDir {
    let tmp = tempfile::tempdir().unwrap();
    for (name, text) in files {
        fs::write(tmp.path().join(name), text).unwrap();
    }
    tmp
}

#[test]
fn directory_with_valid_cases_passes_and_ignores_markdown_and_dotfiles() {
    let tmp = write_dir(&[
        ("demo-case.yaml", valid_case()),
        ("README.md", "# readme".into()),
        ("CODING-NOTES.md", "# notes".into()),
        (".gitkeep", String::new()),
    ]);
    let report = validate_path(tmp.path(), &repo_taxonomy());
    assert!(report.is_ok(), "{}", show(&report.issues));
    assert_eq!(report.cases.len(), 1);
}

#[test]
fn duplicate_slug_across_files_fails() {
    let tmp = write_dir(&[
        ("a-case.yaml", case_with("a-case", &AXES)),
        ("b-case.yaml", case_with("a-case", &AXES)),
    ]);
    let report = validate_path(tmp.path(), &repo_taxonomy());
    assert!(
        has(&report.issues, "a-case", "duplicate slug"),
        "{}",
        show(&report.issues)
    );
}

#[test]
fn misnamed_file_is_reported_not_skipped() {
    let tmp = write_dir(&[
        ("demo-case.yaml", valid_case()),
        ("other.yml", "x: 1".into()),
    ]);
    let report = validate_path(tmp.path(), &repo_taxonomy());
    assert!(
        has(&report.issues, "other.yml", "unexpected file"),
        "{}",
        show(&report.issues)
    );
}

#[test]
fn empty_and_missing_directories_are_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let report = validate_path(tmp.path(), &repo_taxonomy());
    assert!(report
        .issues
        .iter()
        .any(|i| i.message.contains("no case files found")));

    let report = validate_path(Path::new("/definitely/not/here"), &repo_taxonomy());
    assert!(report
        .issues
        .iter()
        .any(|i| i.message.contains("cannot read the case directory")));
}

#[test]
fn a_missing_taxonomy_is_reported_once_without_piling_on() {
    let tmp = write_dir(&[("demo-case.yaml", valid_case())]);
    let report = validate_path(tmp.path(), Path::new("/definitely/not/here"));
    assert_eq!(report.issues.len(), 1, "{}", show(&report.issues));
    assert!(report.issues[0].location.starts_with("taxonomy:"));
}

#[test]
fn notes_report_hashes_and_single_source_labels_without_failing() {
    let tmp = write_dir(&[("demo-case.yaml", valid_case())]);
    let report = validate_path(tmp.path(), &repo_taxonomy());
    assert!(report.is_ok());
    assert!(report
        .notes
        .iter()
        .any(|n| n.contains("2 of 2 sources have no sha256 yet")));
    assert!(report
        .notes
        .iter()
        .any(|n| n.contains("2 of 2 sources have no archive_url yet")));
}

// ------------------------------------------------------------------ summary

/// Two cases that differ in known ways, so the counts can be written out by hand.
fn summary_fixture() -> tempfile::TempDir {
    let first = case_with("first-case", &AXES);
    // Second case: two data layers, a different context, and silence on harm_type.
    let mut second = case_with("second-case", &AXES);
    second = second.replacen(
        &entry("data_layer", "raw_signal"),
        &entry("data_layer", "raw_signal, identity_linked"),
        1,
    );
    second = second.replacen(
        &entry("context", "consumer_recreational"),
        &entry("context", "workplace"),
        1,
    );
    second = second.replacen(
        &entry("harm_type", "surveillance"),
        "  harm_type:\n    values: []\n    note: \"The record is silent.\"\n",
        1,
    );
    write_dir(&[("first-case.yaml", first), ("second-case.yaml", second)])
}

fn counts_of(summary: &nancy::cases::summary::Summary, axis: &str) -> Vec<(String, usize)> {
    summary
        .axes
        .iter()
        .find(|a| a.axis == axis)
        .unwrap_or_else(|| panic!("axis {axis} missing from summary"))
        .values
        .clone()
}

#[test]
fn summary_counts_match_the_fixture() {
    let tmp = summary_fixture();
    let report = validate_path(tmp.path(), &repo_taxonomy());
    assert!(report.is_ok(), "{}", show(&report.issues));
    let summary = summarize(&report.cases, &report.taxonomy);

    assert_eq!(summary.cases, 2);
    assert_eq!(summary.limited_information, 0);
    assert_eq!(summary.sources, 4);

    // Same value in both cases counts twice; a second value counts once.
    assert_eq!(
        counts_of(&summary, "data_layer"),
        vec![
            ("raw_signal".to_string(), 2),
            ("identity_linked".to_string(), 1)
        ]
    );
    // Different values count once each, in taxonomy order.
    assert_eq!(
        counts_of(&summary, "context"),
        vec![
            ("consumer_recreational".to_string(), 1),
            ("workplace".to_string(), 1)
        ]
    );
    // A silent axis is counted separately, not as a value.
    let harm_type = summary.axes.iter().find(|a| a.axis == "harm_type").unwrap();
    assert_eq!(harm_type.values, vec![("surveillance".to_string(), 1)]);
    assert_eq!(harm_type.not_stated, 1);
    // Unused values are not listed.
    assert!(counts_of(&summary, "regime").iter().all(|(_, n)| *n > 0));
    // Every axis of the taxonomy appears.
    assert_eq!(summary.axes.len(), 10);
}

// ------------------------------------------------------- the shipped seed set

#[test]
fn shipped_cases_validate() {
    let report = validate_path(&repo_cases(), &repo_taxonomy());
    assert!(report.is_ok(), "{}", show(&report.issues));
    assert!(report.cases.len() >= 3, "expected the three seed cases");
}

#[test]
fn every_shipped_case_has_two_dated_sources_and_a_remedy_outcome() {
    let report = validate_path(&repo_cases(), &repo_taxonomy());
    for loaded in &report.cases {
        let name = &loaded.file_name;
        assert!(
            loaded.case.sources.len() >= 2,
            "{name}: fewer than two sources"
        );
        for source in &loaded.case.sources {
            assert!(
                source.retrieved.is_some(),
                "{name}: source without a retrieval date"
            );
        }
        assert!(
            loaded.case.remedy_outcome.is_some(),
            "{name}: no remedy_outcome"
        );
    }
}

#[test]
fn shipped_cases_are_the_three_named_in_the_patch() {
    let report = validate_path(&repo_cases(), &repo_taxonomy());
    let slugs: Vec<&str> = report
        .cases
        .iter()
        .filter_map(|c| c.case.slug.as_deref())
        .collect();
    for expected in [
        "emotiv-insight-neural-data",
        "worldcoin-iris-scan-17-year-old",
        "roblox-persona-facial-age-check",
    ] {
        assert!(slugs.contains(&expected), "missing {expected}: {slugs:?}");
    }
}

#[test]
fn shipped_emotiv_case_uses_the_courts_rol() {
    let report = validate_path(&repo_cases(), &repo_taxonomy());
    let emotiv = report
        .cases
        .iter()
        .find(|c| c.case.slug.as_deref() == Some("emotiv-insight-neural-data"))
        .unwrap();
    let rol = emotiv
        .case
        .identifiers
        .iter()
        .find_map(|i| i.value.as_deref())
        .unwrap();
    // Patch 01: the court's own page gives this rol; the Frontiers paper's rol is wrong.
    assert_eq!(rol, "105.065-2023");
}

#[test]
fn shipped_cases_hold_no_copies_of_sources() {
    // The dataset points at sources; it must not carry them. A very long text field is the usual
    // sign that an article or judgment was pasted in.
    for entry in fs::read_dir(repo_cases()).unwrap().filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "yaml") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        for (number, line) in text.lines().enumerate() {
            assert!(
                line.len() < 900,
                "{}:{} has a {}-character line; summarise instead of pasting",
                path.display(),
                number + 1,
                line.len()
            );
        }
    }
}

// ----------------------------------------------- schema and validator agree

fn schema_validator() -> jsonschema::Validator {
    let text = fs::read_to_string(repo_root().join("schemas/case.schema.json")).unwrap();
    let schema: serde_json::Value = serde_json::from_str(&text).unwrap();
    jsonschema::validator_for(&schema).expect("case.schema.json is a valid schema")
}

fn yaml_to_json(yaml: &str) -> serde_json::Value {
    serde_saphyr::from_str(yaml).expect("test YAML parses")
}

#[test]
fn schema_accepts_the_shipped_cases() {
    let validator = schema_validator();
    for entry in fs::read_dir(repo_cases()).unwrap().filter_map(Result::ok) {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "yaml") {
            continue;
        }
        let json = yaml_to_json(&fs::read_to_string(&path).unwrap());
        let errors: Vec<String> = validator
            .iter_errors(&json)
            .map(|e| format!("{} at {}", e, e.instance_path()))
            .collect();
        assert!(errors.is_empty(), "{}: {errors:?}", path.display());
    }
}

#[test]
fn schema_and_validator_agree_on_rules_both_can_express() {
    let validator = schema_validator();
    let valid = valid_case();
    let cases: Vec<(&str, String)> = vec![
        ("valid", valid.clone()),
        ("bad slug", replace_once(&valid, "slug: demo-case", "slug: Demo_Case")),
        ("bad jurisdiction", replace_once(&valid, "jurisdiction: CL", "jurisdiction: Chile")),
        ("bad information level", replace_once(&valid, "information_level: adequate", "information_level: partial")),
        ("limited without questions", replace_once(&valid, "information_level: adequate", "information_level: limited")),
        ("adequate without identifier", replace_once(&valid, "identifiers:\n  - type: rol\n    value: \"1-2023\"\n    source: src-b\n", "identifiers: []\n")),
        ("bad identifier type", replace_once(&valid, "type: rol", "type: number")),
        ("bad date shape", replace_once(&valid, "decided: \"2023-08-09\"", "decided: \"2023/08/09\"")),
        ("partial date", replace_once(&valid, "decided: \"2023-08-09\"", "decided: \"2023-08\"")),
        ("unknown date", replace_once(&valid, "decided: \"2023-08-09\"", "decided: unknown")),
        ("missing filed", replace_once(&valid, "  filed: unknown\n", "")),
        ("bad party role", replace_once(&valid, "role: respondent", "role: villain")),
        ("bad confidence", replace_once(&valid, "confidence: high", "confidence: certain")),
        ("missing confidence", replace_once(&valid, "    confidence: high\n    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence", "    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence")),
        ("empty values with note", valid.replacen(&entry("data_layer", "raw_signal"), "  data_layer:\n    values: []\n    note: \"Silent.\"\n", 1)),
        ("empty values without note", valid.replacen(&entry("data_layer", "raw_signal"), "  data_layer:\n    values: []\n", 1)),
        ("no evidence", replace_once(&valid, "    evidence:\n      - source: src-a\n        location: \"p. 1\"\n  permanence", "    evidence: []\n  permanence")),
        ("evidence without location", replace_once(&valid, "      - source: src-a\n        location: \"p. 1\"\n  permanence", "      - source: src-a\n  permanence")),
        ("one source", valid.split("  - id: src-b").next().unwrap().to_string()),
        ("bad source kind", replace_once(&valid, "kind: court", "kind: blog")),
        ("bad url", replace_once(&valid, "url: \"https://example.org/a\"", "url: \"example.org/a\"")),
        ("no retrieved", replace_once(&valid, "    retrieved: \"2026-11-30\"\n", "")),
        ("no sha256 key", replace_once(&valid, "    sha256: null\n", "")),
        ("bad sha256", replace_once(&valid, "sha256: null", "sha256: \"abc\"")),
        ("good sha256", replace_once(&valid, "sha256: null", &format!("sha256: \"{}\"", "b".repeat(64)))),
        ("no archive_url key", replace_once(&valid, "    archive_url: null\n", "")),
        ("good archive_url", replace_once(&valid, "archive_url: null", "archive_url: \"https://web.archive.org/web/1/https://example.org/a\"")),
        ("unknown key", replace_once(&valid, "title:", "titel:")),
        ("unknown nested key", replace_once(&valid, "role: respondent", "role: respondent\n    age: 3")),
        ("empty remedy_outcome", replace_once(&valid, "remedy_outcome: \"Something was decided.\"", "remedy_outcome: \"  \"")),
    ];
    for (name, yaml) in cases {
        let rust_ok = check(&yaml).is_empty();
        let schema_ok = validator.is_valid(&yaml_to_json(&yaml));
        assert_eq!(
            rust_ok, schema_ok,
            "{name}: rust={rust_ok} schema={schema_ok}\n{yaml}"
        );
    }
}

// ---------------------------------------------------------- the binary itself

fn nancy() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nancy"));
    cmd.current_dir(repo_root());
    cmd
}

#[test]
fn cli_validate_passes_on_the_shipped_cases() {
    let out = nancy().args(["cases", "validate"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.contains("3 cases at cases/public: no problems found"),
        "{stdout}"
    );
    assert!(stdout.contains("note:"), "{stdout}");
}

#[test]
fn cli_validate_fails_with_located_messages() {
    let broken = replace_once(&valid_case(), "values: [raw_signal]", "values: [nope]");
    let tmp = write_dir(&[("demo-case.yaml", broken)]);
    let out = nancy()
        .args(["cases", "validate", "--path"])
        .arg(tmp.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains(
            "error: demo-case.coding.data_layer: `nope` is not a term on axis `data_layer`"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("1 problem found in"), "{stderr}");
}

#[test]
fn cli_summary_prints_counts() {
    let out = nancy().args(["cases", "summary"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        stdout.starts_with("3 cases (2 with limited public information)"),
        "{stdout}"
    );
    assert!(
        stdout.contains("affected_group: adult_consumer 1, minor 2"),
        "{stdout}"
    );
    assert!(stdout.contains("(record silent) 1"), "{stdout}");
    assert!(stdout.contains("not of how common anything is"), "{stdout}");
}

#[test]
fn cli_summary_refuses_an_invalid_set() {
    let broken = replace_once(&valid_case(), "values: [raw_signal]", "values: [nope]");
    let tmp = write_dir(&[("demo-case.yaml", broken)]);
    let out = nancy()
        .args(["cases", "summary", "--path"])
        .arg(tmp.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty(), "nothing should be counted");
    assert!(String::from_utf8_lossy(&out.stderr).contains("not counting an invalid case set"));
}
