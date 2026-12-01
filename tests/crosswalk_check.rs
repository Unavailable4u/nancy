// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests for the crosswalks and `nancy taxonomy crosswalk-check` (Patch 11).
//!
//! The first group breaks one rule at a time in a small synthetic taxonomy. The later groups
//! check the shipped `taxonomy/v0` against the fixed decisions of the patch guide and run the
//! compiled binary.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nancy::taxonomy::crosswalk::{check, Relation, Report, State, CASE_FIELDS};

// ---------------------------------------------------------------- fixtures

const AXIS: &str = r#"id: demo
label: { en: "Demo", es: "Demostración" }
description: { en: "A demo axis.", es: "Un eje de demostración." }
es_review: pending
terms:
  - id: first
    label: { en: "First", es: "Primero" }
    definition: { en: "A definition.", es: "Una definición." }
    status: draft
    es_review: pending
    sources: ["authors' judgement"]
  - id: second
    label: { en: "Second", es: "Segundo" }
    definition: { en: "A definition.", es: "Una definición." }
    status: draft
    es_review: pending
    sources: ["authors' judgement"]
"#;

const TAGS: &str = r#"status: provisional
tags:
  - id: alpha
    description: "A synthetic tag."
  - id: beta
    description: "Another synthetic tag."
"#;

const TARGET: &str = r#"id: demo-target
title: "A synthetic target"
publisher: "Nobody"
licence: "not stated"
retrieved: "2026-12-01"
verification: primary
definitions_read: true
sources: ["https://example.org/list"]
elements:
  - id: E-1
    name: "One"
    mandatory: true
    values:
      - { id: red, name: "Red" }
  - id: E-2
    name: "Two"
    mandatory: true
"#;

const CROSSWALK: &str = r#"target: demo-target
title: "Synthetic crosswalk"
state: mapped
status: draft
mappings:
  - from: demo.first
    relation: partial
    to: [E-1/red]
    sources: ["authors' judgement"]
  - from: demo.second
    relation: none
    to: []
    note: "No counterpart."
    sources: ["authors' judgement"]
"#;

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let fixture = Self {
            dir: tempfile::tempdir().unwrap(),
        };
        fixture.write("axes/demo.yaml", AXIS);
        fixture.write("VERSION", "0.1.0\n");
        fixture.write("CHANGELOG.md", "## [0.1.0]\n");
        fixture.write("clause_tags.yaml", TAGS);
        fixture.write("crosswalk/demo-target.yaml", CROSSWALK);
        fixture.write("crosswalk/targets/demo-target.yaml", TARGET);
        fixture
    }

    fn write(&self, name: &str, text: &str) {
        let path = self.dir.path().join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }

    /// Replace `from` with `to` in a file. Panics if `from` is not there, so a test cannot pass
    /// by editing nothing.
    fn edit(&self, name: &str, from: &str, to: &str) -> &Self {
        let path = self.dir.path().join(name);
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains(from), "{name} does not contain {from:?}");
        fs::write(path, text.replacen(from, to, 1)).unwrap();
        self
    }

    fn crosswalk(&self, from: &str, to: &str) -> &Self {
        self.edit("crosswalk/demo-target.yaml", from, to)
    }

    fn target(&self, from: &str, to: &str) -> &Self {
        self.edit("crosswalk/targets/demo-target.yaml", from, to)
    }

    fn append(&self, text: &str) -> &Self {
        let path = self.dir.path().join("crosswalk/demo-target.yaml");
        let old = fs::read_to_string(&path).unwrap();
        fs::write(path, old + text).unwrap();
        self
    }

    fn check(&self) -> Report {
        check(self.dir.path())
    }

    #[track_caller]
    fn expect(&self, needle: &str) {
        let report = self.check();
        let shown = show(&report);
        assert!(shown.contains(needle), "expected {needle:?} in:\n{shown}");
    }
}

fn show(report: &Report) -> String {
    report
        .issues
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

fn entry(from: &str, relation: &str, to: &str) -> String {
    format!(
        "  - from: {from}\n    relation: {relation}\n    to: [{to}]\n    note: \"Synthetic.\"\n    \
         sources: [\"authors' judgement\"]\n"
    )
}

// ------------------------------------------------- the small fixture passes

#[test]
fn a_valid_small_crosswalk_passes_and_is_summarised() {
    let report = Fixture::new().check();
    assert!(report.is_ok(), "{}", show(&report));
    let target = &report.targets[0];
    assert_eq!(target.state, State::Mapped);
    assert_eq!(target.mappings(), 2);
    assert_eq!(target.relations[&Relation::NoCounterpart], 1);
    assert_eq!(target.elements, 2);
    // E-1 is reached through one of its values; nothing reaches E-2.
    assert_eq!(target.mandatory_without_source, ["E-2"]);
}

#[test]
fn an_element_reached_only_by_none_still_has_no_source() {
    let fixture = Fixture::new();
    fixture.crosswalk(
        "relation: partial\n    to: [E-1/red]",
        "relation: none\n    to: []\n    note: \"x\"",
    );
    let report = fixture.check();
    assert!(report.is_ok(), "{}", show(&report));
    assert_eq!(report.targets[0].mandatory_without_source, ["E-1", "E-2"]);
}

// ------------------------------------------------- referenced ids must exist

#[test]
fn an_unknown_target_element_is_reported() {
    let fixture = Fixture::new();
    fixture.crosswalk("to: [E-1/red]", "to: [E-9]");
    fixture.expect("target id `E-9` is not in targets/demo-target.yaml");
}

#[test]
fn an_unknown_target_value_is_reported() {
    let fixture = Fixture::new();
    fixture.crosswalk("to: [E-1/red]", "to: [E-1/blue]");
    fixture.expect("target id `E-1/blue` is not in");
}

#[test]
fn unknown_nancy_items_are_reported() {
    for (from, message) in [
        ("demo.third", "`third` is not a term of axis `demo`"),
        ("nope.first", "`nope` is not an axis"),
        ("nope", "`nope` is not an axis"),
        ("case.nope", "`nope` is not a case-record field"),
        ("tag.gamma", "`gamma` is not a clause tag"),
    ] {
        let fixture = Fixture::new();
        fixture.append(&entry(from, "partial", "E-2"));
        fixture.expect(message);
    }
}

#[test]
fn case_fields_and_tags_can_be_mapped() {
    let fixture = Fixture::new();
    fixture.append(&entry("case.title", "partial", "E-2"));
    fixture.append(&entry("tag.alpha", "partial", "E-2"));
    fixture.append(&entry("tag.beta", "partial", "E-2"));
    let report = fixture.check();
    assert!(report.is_ok(), "{}", show(&report));
}

// ------------------------------------------------- relation and source rules

#[test]
fn every_mapping_needs_a_relation_and_a_source() {
    let fixture = Fixture::new();
    fixture.crosswalk("    relation: partial\n", "");
    fixture.expect("missing relation");

    let fixture = Fixture::new();
    fixture.crosswalk("sources: [\"authors' judgement\"]", "sources: []");
    fixture.expect("demo-target.mapping#1 (demo.first): no sources");

    let fixture = Fixture::new();
    fixture.crosswalk(
        "sources: [\"authors' judgement\"]",
        "sources: [\"a hunch\"]",
    );
    fixture.expect("invalid source `a hunch`");
}

#[test]
fn an_unknown_relation_or_key_fails_with_a_position() {
    let fixture = Fixture::new();
    fixture.crosswalk("relation: partial", "relation: close");
    fixture.expect("demo-target.yaml: line ");

    let fixture = Fixture::new();
    fixture.crosswalk("    relation: partial", "    relaton: partial");
    fixture.expect("unknown field `relaton`");
}

#[test]
fn none_takes_no_target_and_needs_a_note() {
    let fixture = Fixture::new();
    fixture.crosswalk("to: []", "to: [E-2]");
    fixture.expect("relation `none` must have an empty `to`");

    let fixture = Fixture::new();
    fixture.crosswalk("    note: \"No counterpart.\"\n", "");
    fixture.expect("relation `none` needs a note");
}

#[test]
fn other_relations_need_a_target() {
    let fixture = Fixture::new();
    fixture.crosswalk("to: [E-1/red]", "to: []");
    fixture.expect("relation `partial` needs a target");
}

#[test]
fn none_cannot_sit_beside_another_entry_for_the_same_item() {
    let fixture = Fixture::new();
    fixture.append(&entry("demo.second", "partial", "E-2"));
    fixture.expect("demo-target.demo.second: a `none` entry must be the only entry");
}

#[test]
fn the_same_pair_cannot_be_mapped_twice() {
    let fixture = Fixture::new();
    fixture.append(&entry("demo.first", "broader", "E-1/red"));
    fixture.expect("`demo.first` is mapped to `E-1/red` more than once");
}

#[test]
fn exact_takes_one_target_and_needs_definitions_that_were_read() {
    let fixture = Fixture::new();
    fixture.crosswalk(
        "relation: partial\n    to: [E-1/red]",
        "relation: exact\n    to: [E-1/red]",
    );
    assert!(fixture.check().is_ok());
    fixture.target("definitions_read: true", "definitions_read: false");
    fixture.expect("relation `exact` is not allowed");

    let fixture = Fixture::new();
    fixture.crosswalk(
        "relation: partial\n    to: [E-1/red]",
        "relation: exact\n    to: [E-1, E-2]",
    );
    fixture.expect("relation `exact` takes one target");
}

// ------------------------------------------------- coverage

#[test]
fn a_term_without_a_decision_fails_the_check() {
    let fixture = Fixture::new();
    // A term added to the taxonomy later.
    fixture.edit(
        "axes/demo.yaml",
        "  - id: second",
        "  - id: third\n    label: { en: \"T\", es: \"T\" }\n    definition: { en: \"T.\", es: \"T.\" }\n    status: draft\n    es_review: pending\n    sources: [\"authors' judgement\"]\n  - id: second",
    );
    fixture.expect("demo-target.demo.third: no decision recorded");
}

#[test]
fn a_deprecated_term_needs_no_decision() {
    let fixture = Fixture::new();
    fixture.edit(
        "axes/demo.yaml",
        "  - id: second",
        "  - id: old\n    label: { en: \"O\", es: \"O\" }\n    definition: { en: \"O.\", es: \"O.\" }\n    status: draft\n    es_review: pending\n    sources: [\"authors' judgement\"]\n    deprecated: true\n    replaced_by: first\n  - id: second",
    );
    let report = fixture.check();
    assert!(report.is_ok(), "{}", show(&report));
}

#[test]
fn an_axis_must_be_mapped_or_listed_as_an_extension() {
    let fixture = Fixture::new();
    fixture.write(
        "axes/other.yaml",
        &AXIS.replace("id: demo\n", "id: other\n"),
    );
    fixture.expect("demo-target.other: axis is neither mapped nor listed under extensions");

    fixture.append("extensions:\n  - field: other\n    reason: \"Cannot be expressed.\"\n");
    let report = fixture.check();
    assert!(report.is_ok(), "{}", show(&report));
    assert_eq!(report.targets[0].extensions, ["other"]);
}

#[test]
fn a_whole_axis_mapping_covers_its_terms() {
    let fixture = Fixture::new();
    fixture.write(
        "axes/other.yaml",
        &AXIS.replace("id: demo\n", "id: other\n"),
    );
    fixture.append(&entry("other", "partial", "E-2"));
    let report = fixture.check();
    assert!(report.is_ok(), "{}", show(&report));
}

#[test]
fn extension_rules() {
    let fixture = Fixture::new();
    fixture.append("extensions:\n  - field: demo\n    reason: \"x\"\n");
    fixture.expect("axis is listed as an extension and also mapped");

    let fixture = Fixture::new();
    fixture.append("extensions:\n  - field: ghost\n    reason: \"x\"\n");
    fixture.expect("`ghost` is not an axis");

    let fixture = Fixture::new();
    fixture.write(
        "axes/other.yaml",
        &AXIS.replace("id: demo\n", "id: other\n"),
    );
    fixture.append("extensions:\n  - field: other\n  - field: other\n    reason: \"x\"\n");
    fixture.expect("an extension needs a reason");
    fixture.expect("`other` is listed more than once");
}

#[test]
fn once_one_tag_is_mapped_every_tag_needs_a_decision() {
    let fixture = Fixture::new();
    fixture.append(&entry("tag.alpha", "partial", "E-2"));
    fixture.expect("demo-target.tag.beta: no decision recorded");
}

// ------------------------------------------------- files and target lists

#[test]
fn a_mapped_crosswalk_needs_its_target_list() {
    let fixture = Fixture::new();
    fs::remove_file(
        fixture
            .dir
            .path()
            .join("crosswalk/targets/demo-target.yaml"),
    )
    .unwrap();
    fixture.expect("no local target list at crosswalk/targets/demo-target.yaml");
}

#[test]
fn an_orphan_target_list_and_a_stray_file_are_reported() {
    let fixture = Fixture::new();
    fixture.write("crosswalk/targets/lonely.yaml", TARGET);
    fixture.write("crosswalk/notes.yml", "x: 1\n");
    fixture.expect("targets/lonely.yaml: target list has no crosswalk file");
    fixture.expect("crosswalk/notes.yml: unexpected entry");
}

#[test]
fn a_missing_crosswalk_folder_is_not_a_pass() {
    let fixture = Fixture::new();
    fs::remove_dir_all(fixture.dir.path().join("crosswalk")).unwrap();
    fixture.expect("no crosswalk files found");
}

#[test]
fn target_names_must_match_file_names() {
    let fixture = Fixture::new();
    fixture.crosswalk("target: demo-target", "target: other");
    fixture.target("id: demo-target", "id: other");
    fixture.expect("target must be `demo-target`");
    fixture.expect("id must be `demo-target`");
}

#[test]
fn target_list_rules() {
    for (from, to, message) in [
        ("id: E-2", "id: E-1", "duplicate element id"),
        ("id: E-2", "id: \"E 2\"", "id is missing or has characters"),
        ("name: \"Two\"", "name: \" \"", "name is missing or empty"),
        (
            "retrieved: \"2026-12-01\"",
            "retrieved: \"today\"",
            "retrieved must be a date",
        ),
        ("verification: primary\n", "", "verification is missing"),
        (
            "definitions_read: true\n",
            "",
            "definitions_read is missing",
        ),
        ("licence: \"not stated\"\n", "", "licence is missing"),
        (
            "sources: [\"https://example.org/list\"]",
            "sources: []",
            "targets/demo-target: no sources",
        ),
        (
            "      - { id: red, name: \"Red\" }",
            "      - { id: red, name: \"Red\" }\n      - { id: red, name: \"Again\" }",
            "duplicate value id `red`",
        ),
    ] {
        let fixture = Fixture::new();
        fixture.target(from, to);
        fixture.expect(message);
    }
}

#[test]
fn a_pending_crosswalk_gives_a_reason_and_maps_nothing() {
    let fixture = Fixture::new();
    fixture.write(
        "crosswalk/later.yaml",
        "target: later\ntitle: \"Later\"\nstate: pending\nstatus: draft\npending_reason: \"Unpublished.\"\nsources: [\"https://example.org\"]\n",
    );
    let report = fixture.check();
    assert!(report.is_ok(), "{}", show(&report));

    fixture.edit(
        "crosswalk/later.yaml",
        "pending_reason: \"Unpublished.\"\n",
        "",
    );
    fixture.expect("a pending crosswalk must give a pending_reason");

    fixture.edit(
        "crosswalk/later.yaml",
        "status: draft\n",
        "status: draft\nmappings:\n  - from: demo\n    relation: partial\n    to: [x]\n    sources: [\"authors' judgement\"]\n",
    );
    fixture.expect("a pending crosswalk cannot have mappings");
}

#[test]
fn an_invalid_taxonomy_is_reported_and_nothing_else_is_checked() {
    let fixture = Fixture::new();
    fixture.edit("VERSION", "0.1.0", "next");
    let report = fixture.check();
    assert!(!report.is_ok());
    assert!(report.targets.is_empty());
    assert!(show(&report).contains("VERSION"));
}

#[test]
fn every_problem_is_listed_not_just_the_first() {
    let fixture = Fixture::new();
    fixture
        .crosswalk("to: [E-1/red]", "to: [E-9]")
        .crosswalk("    note: \"No counterpart.\"\n", "");
    assert_eq!(
        fixture.check().issues.len(),
        2,
        "{}",
        show(&fixture.check())
    );
}

// ------------------------------------------------- the shipped taxonomy

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

fn shipped() -> Report {
    let report = check(&repo("taxonomy/v0"));
    assert!(report.is_ok(), "{}", show(&report));
    report
}

fn read(path: &str) -> String {
    fs::read_to_string(repo(path)).unwrap()
}

#[test]
fn the_shipped_crosswalks_pass_and_cover_the_four_targets() {
    let report = shipped();
    let names: Vec<&str> = report.targets.iter().map(|t| t.target.as_str()).collect();
    assert_eq!(names, ["externado", "iso-25870", "oecd", "science"]);
}

#[test]
fn nothing_is_mapped_to_the_unpublished_iso_standard() {
    let report = shipped();
    let iso = report
        .targets
        .iter()
        .find(|t| t.target == "iso-25870")
        .unwrap();
    assert_eq!(iso.state, State::Pending);
    assert_eq!(iso.mappings(), 0);
}

#[test]
fn the_oecd_list_has_29_criteria_of_which_7_are_mandatory() {
    let list = read("taxonomy/v0/crosswalk/targets/oecd.yaml");
    let ids = list.lines().filter(|l| l.starts_with("  - id: c")).count();
    let mandatory = list.lines().filter(|l| *l == "    mandatory: true").count();
    assert_eq!((ids, mandatory), (29, 7));
}

#[test]
fn the_oecd_extensions_are_the_ones_the_patch_names() {
    let report = shipped();
    let oecd = report.targets.iter().find(|t| t.target == "oecd").unwrap();
    let extensions: BTreeSet<&str> = oecd.extensions.iter().map(String::as_str).collect();
    assert_eq!(
        extensions,
        BTreeSet::from([
            "consent_quality",
            "data_layer",
            "permanence",
            "regime",
            "remedy_status"
        ])
    );
}

#[test]
fn the_oecd_adaptation_notice_is_in_the_docs_and_the_data_files() {
    let notice = "This is an adaptation of an original work by the OECD. The opinions expressed \
                  and arguments employed in this adaptation should not be reported as \
                  representing the official views of the OECD or of its Member countries.";
    for path in [
        "docs/crosswalks.md",
        "taxonomy/v0/crosswalk/oecd.yaml",
        "taxonomy/v0/crosswalk/targets/oecd.yaml",
    ] {
        // Compare words only: the files wrap lines and mark comments or quotes.
        let words: Vec<String> = read(path)
            .split_whitespace()
            .filter(|w| *w != "#" && *w != ">")
            .map(str::to_string)
            .collect();
        assert!(words.join(" ").contains(notice), "no notice in {path}");
    }
    assert!(read("docs/crosswalks.md").contains("https://doi.org/10.1787/f326d4ac-en"));
}

#[test]
fn the_five_science_columns_named_by_the_patch_have_a_clause_tag() {
    let text = read("taxonomy/v0/crosswalk/science.yaml");
    for column in [
        "brain_data_mention",
        "sell_trade_rent_forbidden",
        "police_gov_access",
        "algorithm_mentioned",
        "corporate_data_transfer",
    ] {
        let mut from = "";
        let found = text.lines().any(|line| {
            if let Some(item) = line.strip_prefix("  - from: ") {
                from = item;
            }
            from.starts_with("tag.") && line == format!("    to: [{column}]")
        });
        assert!(found, "no clause tag maps to {column}");
    }
}

#[test]
fn the_gaps_document_names_every_extension_and_uncovered_mandatory_element() {
    let gaps = read("docs/crosswalk-gaps.md");
    for target in shipped().targets {
        for field in &target.extensions {
            assert!(
                gaps.contains(&format!("`{field}`")),
                "{}: {field} is not in docs/crosswalk-gaps.md",
                target.target
            );
        }
        for element in &target.mandatory_without_source {
            assert!(
                gaps.contains(&format!("`{element}`")),
                "{}: {element} is not in docs/crosswalk-gaps.md",
                target.target
            );
        }
    }
}

#[test]
fn case_fields_agree_with_the_case_schema() {
    let schema: serde_json::Value =
        serde_json::from_str(&read("schemas/case.schema.json")).unwrap();
    let in_schema: BTreeSet<&str> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(in_schema, BTreeSet::from(CASE_FIELDS));
}

// ------------------------------------------------- the binary

fn nancy(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .args(args)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap()
}

#[test]
fn the_command_passes_on_the_shipped_taxonomy() {
    let out = nancy(&["taxonomy", "crosswalk-check"]);
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{stdout}");
    assert!(stdout.contains("4 targets, no problems found"), "{stdout}");
    assert!(stdout.contains("iso-25870: pending"), "{stdout}");
    assert!(
        stdout.contains("mandatory elements with no Nancy source: c02, c03, c04"),
        "{stdout}"
    );
}

#[test]
fn the_command_exits_1_and_names_the_problem() {
    let fixture = Fixture::new();
    fixture.crosswalk("to: [E-1/red]", "to: [E-9]");
    let path = fixture.dir.path().to_str().unwrap();
    let out = nancy(&["taxonomy", "crosswalk-check", "--path", path]);
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("target id `E-9`"), "{stderr}");
    assert!(stderr.contains("1 problem found"), "{stderr}");
}
