// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests for the taxonomy loader, validator and `nancy taxonomy validate`.
//!
//! The first group triggers each failure rule once (and checks that a valid minimal axis
//! passes). The later groups check the shipped `taxonomy/v0`, keep the JSON Schema and the Rust
//! validator in agreement, and run the compiled binary.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nancy::taxonomy::validate::{
    is_snake_case, is_valid_source, validate_axis_yaml, validate_path,
};
use nancy::taxonomy::Issue;

// ---------------------------------------------------------------- helpers

/// A complete, valid term block. `id` is the only thing callers usually change.
fn term(id: &str) -> String {
    format!(
        r#"  - id: {id}
    label: {{ en: "Label", es: "Etiqueta" }}
    definition: {{ en: "A definition.", es: "Una definición." }}
    status: draft
    es_review: pending
    sources: ["authors' judgement"]
"#
    )
}

/// An axis with the given term blocks.
fn axis_with(terms: &[String]) -> String {
    format!(
        r#"id: demo
label: {{ en: "Demo", es: "Demostración" }}
description: {{ en: "A demo axis.", es: "Un eje de demostración." }}
es_review: pending
terms:
{}"#,
        terms.concat()
    )
}

fn valid_axis() -> String {
    axis_with(&[term("first")])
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

fn repo_taxonomy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/v0")
}

// ------------------------------------------------- one test per failure rule

#[test]
fn valid_minimal_axis_passes() {
    let issues = validate_axis_yaml(&valid_axis());
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn duplicate_id_is_reported_on_the_second_term() {
    let yaml = axis_with(&[term("first"), term("second"), term("first")]);
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "demo.first", "duplicate id `first`"),
        "{}",
        show(&issues)
    );
    assert_eq!(issues.len(), 1, "{}", show(&issues));
    assert!(issues[0].message.contains("term 1") && issues[0].message.contains("term 3"));
}

#[test]
fn missing_spanish_label_is_reported() {
    let yaml = valid_axis().replace(
        r#"label: { en: "Label", es: "Etiqueta" }"#,
        r#"label: { en: "Label" }"#,
    );
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "demo.first", "Spanish label (es) is missing"),
        "{}",
        show(&issues)
    );
}

#[test]
fn missing_whole_definition_reports_both_languages() {
    let yaml = valid_axis().replace(
        "    definition: { en: \"A definition.\", es: \"Una definición.\" }\n",
        "",
    );
    let issues = validate_axis_yaml(&yaml);
    assert!(has(
        &issues,
        "demo.first",
        "English definition (en) is missing"
    ));
    assert!(has(
        &issues,
        "demo.first",
        "Spanish definition (es) is missing"
    ));
}

#[test]
fn empty_definition_is_reported() {
    let yaml = valid_axis().replace(r#"en: "A definition.""#, r#"en: "   ""#);
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "demo.first", "English definition (en) is empty"),
        "{}",
        show(&issues)
    );
}

#[test]
fn bad_id_format_is_reported_for_terms_and_axes() {
    for bad in ["Raw_Signal", "raw-signal", "1raw", "raw__signal", "raw_"] {
        let issues = validate_axis_yaml(&axis_with(&[term(&format!("\"{bad}\""))]));
        assert!(
            has(&issues, &format!("demo.{bad}"), "not snake_case"),
            "{bad}: {}",
            show(&issues)
        );
    }
    let issues = validate_axis_yaml(&valid_axis().replace("id: demo", "id: Demo"));
    assert!(has(&issues, "Demo", "not snake_case"), "{}", show(&issues));
}

#[test]
fn unknown_key_fails_loudly_with_a_position() {
    let yaml = valid_axis().replace("    definition:", "    defintion:");
    let issues = validate_axis_yaml(&yaml);
    assert_eq!(issues.len(), 1, "{}", show(&issues));
    assert!(
        issues[0].message.contains("unknown field `defintion`"),
        "{}",
        show(&issues)
    );
    assert!(issues[0].message.starts_with("line "), "{}", show(&issues));
}

#[test]
fn unknown_key_inside_a_label_fails() {
    let yaml = valid_axis().replace(
        r#"label: { en: "Label", es: "Etiqueta" }"#,
        r#"label: { en: "Label", es: "Etiqueta", fr: "Étiquette" }"#,
    );
    let issues = validate_axis_yaml(&yaml);
    assert!(
        issues[0].message.contains("unknown field `fr`"),
        "{}",
        show(&issues)
    );
}

#[test]
fn duplicate_yaml_key_fails() {
    let yaml = valid_axis().replace(
        "    status: draft\n",
        "    status: draft\n    status: reviewed\n",
    );
    let issues = validate_axis_yaml(&yaml);
    assert!(
        issues[0].message.contains("duplicate mapping key"),
        "{}",
        show(&issues)
    );
}

#[test]
fn unknown_status_value_fails() {
    let yaml = valid_axis().replace("status: draft", "status: finished");
    let issues = validate_axis_yaml(&yaml);
    assert!(
        issues[0].message.contains("unknown variant `finished`"),
        "{}",
        show(&issues)
    );
}

#[test]
fn deprecated_without_replacement_is_reported() {
    let yaml = axis_with(&[term("first") + "    deprecated: true\n"]);
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "demo.first", "must name its replacement"),
        "{}",
        show(&issues)
    );
}

// ----------------------------------------- the extra rules added in this patch

#[test]
fn deprecation_with_a_valid_replacement_passes() {
    let old = term("old") + "    deprecated: true\n    replaced_by: new\n";
    let issues = validate_axis_yaml(&axis_with(&[old, term("new")]));
    assert!(issues.is_empty(), "{}", show(&issues));
}

#[test]
fn replacement_must_exist_not_be_self_and_not_be_deprecated() {
    let ghost = term("old") + "    deprecated: true\n    replaced_by: ghost\n";
    let issues = validate_axis_yaml(&axis_with(&[ghost]));
    assert!(
        has(&issues, "demo.old", "`ghost` is not a term in this axis"),
        "{}",
        show(&issues)
    );

    let selfref = term("old") + "    deprecated: true\n    replaced_by: old\n";
    let issues = validate_axis_yaml(&axis_with(&[selfref]));
    assert!(
        has(&issues, "demo.old", "points to the term itself"),
        "{}",
        show(&issues)
    );

    let a = term("a") + "    deprecated: true\n    replaced_by: b\n";
    let b = term("b") + "    deprecated: true\n    replaced_by: a\n";
    let issues = validate_axis_yaml(&axis_with(&[a, b]));
    assert!(
        has(&issues, "demo.a", "is itself deprecated"),
        "{}",
        show(&issues)
    );
    assert!(
        has(&issues, "demo.b", "is itself deprecated"),
        "{}",
        show(&issues)
    );
}

#[test]
fn replaced_by_on_an_active_term_is_reported() {
    let t = term("first") + "    replaced_by: second\n";
    let issues = validate_axis_yaml(&axis_with(&[t, term("second")]));
    assert!(
        has(&issues, "demo.first", "not deprecated"),
        "{}",
        show(&issues)
    );
}

#[test]
fn missing_or_malformed_sources_are_reported() {
    let none = valid_axis().replace(r#"sources: ["authors' judgement"]"#, "sources: []");
    assert!(has(&validate_axis_yaml(&none), "demo.first", "no sources"));

    let absent = valid_axis().replace("    sources: [\"authors' judgement\"]\n", "");
    assert!(has(
        &validate_axis_yaml(&absent),
        "demo.first",
        "no sources"
    ));

    let vague = valid_axis().replace(r#"["authors' judgement"]"#, r#"["Emotiv petition"]"#);
    assert!(has(
        &validate_axis_yaml(&vague),
        "demo.first",
        "invalid source `Emotiv petition`"
    ));

    let good = valid_axis().replace(
        r#"["authors' judgement"]"#,
        r#"["https://example.org/x", "doi:10.3389/fpsyg.2024.1330439"]"#,
    );
    assert!(validate_axis_yaml(&good).is_empty());
}

#[test]
fn missing_status_and_es_review_are_reported() {
    let yaml = valid_axis().replace("    status: draft\n    es_review: pending\n", "");
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "demo.first", "status is missing"),
        "{}",
        show(&issues)
    );
    assert!(
        has(&issues, "demo.first", "es_review is missing"),
        "{}",
        show(&issues)
    );
}

#[test]
fn signing_off_spanish_with_an_open_todo_is_reported() {
    let yaml = valid_axis()
        .replace(
            "Una definición.",
            "Una definición. TODO(es-legal): revisar.",
        )
        .replace(
            "    es_review: pending\n    sources",
            "    es_review: done\n    sources",
        );
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "demo.first", "still contains TODO(es-legal)"),
        "{}",
        show(&issues)
    );
}

#[test]
fn todo_marker_is_fine_while_review_is_pending() {
    let yaml = valid_axis().replace(
        "Una definición.",
        "Una definición. TODO(es-legal): revisar.",
    );
    assert!(validate_axis_yaml(&yaml).is_empty());
}

#[test]
fn axis_without_terms_or_with_missing_fields_is_reported() {
    let issues = validate_axis_yaml("id: demo\n");
    assert!(has(&issues, "demo", "axis has no terms"));
    assert!(has(&issues, "demo", "English label (en) is missing"));
    assert!(has(&issues, "demo", "Spanish description (es) is missing"));
    assert!(has(&issues, "demo", "es_review is missing"));
}

#[test]
fn mappings_inside_an_axis_file_are_rejected() {
    // Crosswalks live in `crosswalk/*.yaml`, never inside the axis files (Patch 11).
    let yaml = axis_with(&[term("first") + "    crosswalk:\n      oecd: [anything]\n"]);
    let issues = validate_axis_yaml(&yaml);
    assert!(
        has(&issues, "input", "unknown field `crosswalk`"),
        "{}",
        show(&issues)
    );
}

#[test]
fn every_problem_is_listed_not_just_the_first() {
    let yaml = valid_axis()
        .replace(r#"es: "Etiqueta""#, r#"es: """#)
        .replace(r#"sources: ["authors' judgement"]"#, "sources: []");
    let issues = validate_axis_yaml(&yaml);
    assert!(has(&issues, "demo.first", "Spanish label (es) is empty"));
    assert!(has(&issues, "demo.first", "no sources"));
}

// ------------------------------------------------- directory-level checks

fn write_taxonomy(dir: &Path, axis_file: &str, axis_yaml: &str, version: &str, changelog: &str) {
    fs::create_dir_all(dir.join("axes")).unwrap();
    fs::write(dir.join("axes").join(axis_file), axis_yaml).unwrap();
    fs::write(dir.join("VERSION"), version).unwrap();
    fs::write(dir.join("CHANGELOG.md"), changelog).unwrap();
}

#[test]
fn small_valid_directory_passes_and_is_counted() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        "demo.yaml",
        &valid_axis(),
        "1.2.3\n",
        "## [1.2.3] - today\n",
    );
    let report = validate_path(tmp.path());
    assert!(report.is_ok(), "{}", show(&report.issues));
    assert_eq!(report.summary.axes, 1);
    assert_eq!(report.summary.terms, 1);
    assert_eq!(report.summary.es_pending, 1);
    assert_eq!(report.summary.version.as_deref(), Some("1.2.3"));
}

#[test]
fn axis_id_must_match_file_name() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        "other.yaml",
        &valid_axis(),
        "0.1.0",
        "## [0.1.0]\n",
    );
    let report = validate_path(tmp.path());
    assert!(
        has(
            &report.issues,
            "demo",
            "does not match its file name `other.yaml`"
        ),
        "{}",
        show(&report.issues)
    );
}

#[test]
fn version_and_changelog_are_checked() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        "demo.yaml",
        &valid_axis(),
        "v0.1",
        "## [0.1.0]\n",
    );
    assert!(has(
        &validate_path(tmp.path()).issues,
        "VERSION",
        "not MAJOR.MINOR.PATCH"
    ));

    write_taxonomy(
        tmp.path(),
        "demo.yaml",
        &valid_axis(),
        "0.2.0",
        "## [0.1.0]\n",
    );
    assert!(has(
        &validate_path(tmp.path()).issues,
        "CHANGELOG.md",
        "no entry for version 0.2.0"
    ));
}

#[test]
fn stray_non_yaml_file_in_axes_is_reported_but_dotfiles_are_not() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        "demo.yaml",
        &valid_axis(),
        "0.1.0",
        "## [0.1.0]\n",
    );
    fs::write(tmp.path().join("axes/.gitkeep"), "").unwrap();
    assert!(validate_path(tmp.path()).is_ok());
    fs::write(tmp.path().join("axes/notes.yml"), "x: 1").unwrap();
    assert!(has(
        &validate_path(tmp.path()).issues,
        "notes.yml",
        "unexpected file"
    ));
}

#[test]
fn problems_in_several_files_are_all_reported() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        "demo.yaml",
        &valid_axis(),
        "0.1.0",
        "## [0.1.0]\n",
    );
    fs::write(
        tmp.path().join("axes/broken.yaml"),
        "id: broken\nbogus: 1\n",
    )
    .unwrap();
    fs::write(tmp.path().join("axes/empty.yaml"), "id: empty\n").unwrap();
    let report = validate_path(tmp.path());
    assert!(has(&report.issues, "broken.yaml", "unknown field `bogus`"));
    assert!(has(&report.issues, "empty", "axis has no terms"));
}

#[test]
fn missing_directory_is_a_clear_error() {
    let report = validate_path(Path::new("/definitely/not/here"));
    assert_eq!(report.issues.len(), 1);
    assert!(report.issues[0].message.contains("not found"));
}

// -------------------------------------------------- the shipped taxonomy

#[test]
fn shipped_taxonomy_passes() {
    let report = validate_path(&repo_taxonomy());
    assert!(report.is_ok(), "{}", show(&report.issues));
    assert_eq!(report.summary.axes, 10);
    assert_eq!(report.summary.terms, 66);
}

/// The ids released in 0.1.0. Terms are never deleted after release, so every id here must still
/// exist (active or deprecated) in every later version. Add a new list for each release; never
/// remove entries.
const RELEASED_0_1_0: &[(&str, &[&str])] = &[
    (
        "data_layer",
        &[
            "raw_signal",
            "derived_metric",
            "inferred_mental_state",
            "model_embedded",
            "biometric_template",
            "identity_linked",
        ],
    ),
    ("permanence", &["structural", "functional", "unknown"]),
    (
        "context",
        &[
            "consumer_recreational",
            "workplace",
            "education",
            "wellness_nonmedical",
            "state_or_law_enforcement",
            "identity_verification",
            "gaming_or_social_platform",
            "research",
        ],
    ),
    (
        "affected_group",
        &[
            "adult_consumer",
            "worker",
            "minor",
            "person_with_condition",
            "other",
        ],
    ),
    (
        "right_affected",
        &[
            "mental_privacy",
            "mental_integrity",
            "cognitive_liberty",
            "identity_continuity",
            "data_protection",
            "consumer_rights",
            "non_discrimination",
            "other",
        ],
    ),
    (
        "harm_type",
        &[
            "reidentification",
            "breach_or_hacking",
            "unauthorized_reuse",
            "commercialization",
            "surveillance",
            "purpose_creep",
            "model_training_use",
            "coerced_collection",
        ],
    ),
    ("harm_status", &["realized", "potential", "unknown"]),
    (
        "consent_quality",
        &[
            "none",
            "bundled_in_terms",
            "conditioned_on_service",
            "specific_purpose",
            "withdrawable",
            "guardian_consent_missing",
            "unclear",
        ],
    ),
    (
        "regime",
        &[
            "const_art19_n1",
            "law_19628",
            "law_21719",
            "consumer_law_19496",
            "health_authority_rules",
            "neurorights_bill_13828",
            "foreign_law",
            "none_applicable",
        ],
    ),
    (
        "remedy_status",
        &[
            "none_sought",
            "request_sent",
            "no_response",
            "response_received",
            "litigation_filed",
            "order_issued",
            "attestation_received",
            "challenge_passed",
            "challenge_failed",
            "closed",
        ],
    ),
];

#[test]
fn released_term_ids_are_never_deleted() {
    let loaded = nancy::taxonomy::loader::load_dir(&repo_taxonomy());
    for (axis_id, term_ids) in RELEASED_0_1_0 {
        let axis = loaded
            .axes
            .iter()
            .find(|a| a.axis.id.as_deref() == Some(axis_id))
            .unwrap_or_else(|| panic!("axis `{axis_id}` was removed"));
        for term_id in *term_ids {
            assert!(
                axis.axis
                    .terms
                    .iter()
                    .any(|t| t.id.as_deref() == Some(term_id)),
                "term `{axis_id}.{term_id}` was removed; deprecate it instead"
            );
        }
    }
}

// ------------------------------------------- schema and validator agree

fn schema_validator() -> jsonschema::Validator {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/schema/axis.schema.json"),
    )
    .unwrap();
    let schema: serde_json::Value = serde_json::from_str(&text).unwrap();
    jsonschema::validator_for(&schema).expect("axis.schema.json is a valid schema")
}

fn yaml_to_json(yaml: &str) -> serde_json::Value {
    serde_saphyr::from_str(yaml).expect("test YAML parses")
}

#[test]
fn shipped_axes_conform_to_the_schema() {
    let validator = schema_validator();
    let dir = repo_taxonomy().join("axes");
    let mut count = 0;
    for entry in fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().and_then(|e| e.to_str()) != Some("yaml") {
            continue;
        }
        let instance = yaml_to_json(&fs::read_to_string(&path).unwrap());
        let errors: Vec<String> = validator
            .iter_errors(&instance)
            .map(|e| e.to_string())
            .collect();
        assert!(errors.is_empty(), "{}: {errors:?}", path.display());
        count += 1;
    }
    assert_eq!(count, 10);
}

/// For a set of small variations, the schema and the Rust validator must give the same verdict
/// on the rules both can express. If someone changes one and forgets the other, this fails.
#[test]
fn schema_and_validator_agree_on_rules_both_can_express() {
    let validator = schema_validator();
    let cases: Vec<(&str, String)> = vec![
        ("valid", valid_axis()),
        ("bad axis id", valid_axis().replace("id: demo", "id: Demo")),
        ("bad term id", axis_with(&[term("\"Bad-Id\"")])),
        ("missing es", valid_axis().replace(r#", es: "Etiqueta""#, "")),
        ("empty en", valid_axis().replace(r#"en: "A definition.""#, r#"en: "  ""#)),
        ("no terms", "id: demo\nlabel: { en: a, es: b }\ndescription: { en: a, es: b }\nes_review: pending\nterms: []\n".to_string()),
        ("bad status", valid_axis().replace("status: draft", "status: final")),
        ("bad es_review", valid_axis().replace("es_review: pending\n    sources", "es_review: maybe\n    sources")),
        ("no sources", valid_axis().replace(r#"sources: ["authors' judgement"]"#, "sources: []")),
        ("vague source", valid_axis().replace(r#"["authors' judgement"]"#, r#"["a paper"]"#)),
        ("url source", valid_axis().replace(r#"["authors' judgement"]"#, r#"["https://example.org"]"#)),
        ("doi source", valid_axis().replace(r#"["authors' judgement"]"#, r#"["doi:10.1787/d1a8d965-en"]"#)),
        ("short doi", valid_axis().replace(r#"["authors' judgement"]"#, r#"["doi:10.1/x"]"#)),
        ("deprecated alone", axis_with(&[term("a") + "    deprecated: true\n"])),
        ("deprecated ok", axis_with(&[term("a") + "    deprecated: true\n    replaced_by: b\n", term("b")])),
        ("replaced_by active", axis_with(&[term("a") + "    replaced_by: b\n", term("b")])),
        ("replaced_by deprecated false", axis_with(&[term("a") + "    deprecated: false\n    replaced_by: b\n", term("b")])),
        ("unknown key", valid_axis().replace("    status: draft", "    stauts: draft")),
    ];
    for (name, yaml) in cases {
        let rust_ok = validate_axis_yaml(&yaml).is_empty();
        let schema_ok = validator.is_valid(&yaml_to_json(&yaml));
        assert_eq!(
            rust_ok, schema_ok,
            "{name}: rust={rust_ok} schema={schema_ok}\n{yaml}"
        );
    }
}

#[test]
fn id_and_source_helpers_match_the_schema_patterns() {
    let defs = |name: &str| {
        let mut v = validator_schema_def(name);
        v["$schema"] = "https://json-schema.org/draft/2020-12/schema".into();
        jsonschema::validator_for(&v).unwrap()
    };
    let id = defs("snake_id");
    for s in [
        "a",
        "raw_signal",
        "law_19628",
        "const_art19_n1",
        "",
        "Raw",
        "a__b",
        "a_",
        "_a",
        "1a",
        "a-b",
        "ñ",
    ] {
        assert_eq!(
            is_snake_case(s),
            id.is_valid(&serde_json::json!(s)),
            "snake_id {s:?}"
        );
    }
    let src = defs("source");
    for s in [
        "https://example.org",
        "http://x.y/z",
        "https://",
        "doi:10.3389/abc",
        "doi:10.1/x",
        "doi:10.3389/",
        "authors' judgement",
        "Authors' judgement",
        "a paper",
        "ftp://x",
        "https://a b",
    ] {
        assert_eq!(
            is_valid_source(s),
            src.is_valid(&serde_json::json!(s)),
            "source {s:?}"
        );
    }
}

/// A `$defs` entry of the axis schema as a stand-alone schema document.
fn validator_schema_def(name: &str) -> serde_json::Value {
    let text = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/schema/axis.schema.json"),
    )
    .unwrap();
    let schema: serde_json::Value = serde_json::from_str(&text).unwrap();
    schema["$defs"][name].clone()
}

// ----------------------------------------------------------- the CLI binary

fn nancy() -> Command {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
}

#[test]
fn cli_validate_succeeds_on_the_shipped_taxonomy() {
    let out = nancy()
        .args(["taxonomy", "validate", "--path"])
        .arg(repo_taxonomy())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        stdout.contains("10 axes, 66 terms, no problems found"),
        "{stdout}"
    );
    assert!(stdout.contains("66 pending"), "{stdout}");
}

#[test]
fn cli_default_path_is_taxonomy_v0_relative_to_the_working_directory() {
    let out = nancy()
        .args(["taxonomy", "validate"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

#[test]
fn cli_exits_1_and_prints_axis_dot_term_messages_on_errors() {
    let tmp = tempfile::tempdir().unwrap();
    let broken =
        axis_with(&[term("first"), term("first")]).replace(r#"es: "Etiqueta""#, r#"es: """#);
    write_taxonomy(tmp.path(), "demo.yaml", &broken, "0.1.0", "## [0.1.0]\n");
    let out = nancy()
        .args(["taxonomy", "validate", "--path"])
        .arg(tmp.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("error: demo.first: Spanish label (es) is empty"),
        "{stderr}"
    );
    assert!(
        stderr.contains("error: demo.first: duplicate id `first`"),
        "{stderr}"
    );
    assert!(stderr.contains("3 problems found"), "{stderr}");
    assert!(out.stdout.is_empty());
}

#[test]
fn cli_exits_1_when_the_directory_is_missing() {
    let out = nancy()
        .args(["taxonomy", "validate", "--path", "/definitely/not/here"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}
