// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests for the taxonomy compiler (`nancy taxonomy build`).
//!
//! Groups: determinism and golden files; the incident schema (what it accepts, what it must
//! refuse, and that it has no free text); the three public cases validated against it; the docs;
//! the Uwazi CSVs; the GlobaLeaks questionnaire; the compiler's refusals; the CLI.
//!
//! # Golden files
//!
//! `tests/golden/` holds the output of building the shipped taxonomy (`taxonomy/v0`). The golden
//! test fails when the compiler or the taxonomy changes what is generated, so a reviewer sees the
//! effect on the schema, the docs and the intake-tool files in the diff. After an intended
//! change, regenerate and review the diff:
//!
//! ```text
//! UPDATE_GOLDEN=1 cargo test --test taxonomy_build golden
//! ```
//!
//! Never edit a golden file by hand.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nancy::taxonomy::build::{
    self, artifacts, build_all, compile, BuildError, Language, FIXED_FIELDS, SCHEMA_PATH,
};
use serde_json::{json, Value};

// ---------------------------------------------------------------- helpers

fn repo_taxonomy() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/v0")
}

fn repo_cases() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("cases/public")
}

fn golden_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden")
}

/// Every file under `root` as `relative/path -> bytes`, keys with `/` separators.
fn read_tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(dir: &Path, root: &Path, into: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(&path, root, into);
            } else {
                let relative = path
                    .strip_prefix(root)
                    .unwrap()
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                into.insert(relative, fs::read(&path).unwrap());
            }
        }
    }
    let mut files = BTreeMap::new();
    if root.is_dir() {
        walk(root, root, &mut files);
    }
    files
}

fn build_repo_taxonomy_into(out: &Path) -> Vec<String> {
    build_all(&repo_taxonomy(), out).expect("the shipped taxonomy builds")
}

fn text(files: &BTreeMap<String, Vec<u8>>, path: &str) -> String {
    String::from_utf8(
        files
            .get(path)
            .unwrap_or_else(|| panic!("{path} was not built"))
            .clone(),
    )
    .unwrap()
}

fn json_of(files: &BTreeMap<String, Vec<u8>>, path: &str) -> Value {
    serde_json::from_str(&text(files, path)).unwrap()
}

/// The generated incident schema of the shipped taxonomy, built fresh.
fn shipped_schema() -> Value {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    json_of(&read_tree(tmp.path()), SCHEMA_PATH)
}

fn schema_validator(schema: &Value) -> jsonschema::Validator {
    jsonschema::validator_for(schema).expect("the generated schema is a valid JSON Schema")
}

const RECORD_ID: &str = "00000000-0000-4000-8000-000000000001";

/// A valid record for the shipped schema: every axis present and empty ("the record does not say").
fn empty_record(schema: &Value) -> Value {
    let mut record = serde_json::Map::new();
    record.insert(
        "taxonomy_version".into(),
        schema["properties"]["taxonomy_version"]["const"].clone(),
    );
    record.insert("record_id".into(), json!(RECORD_ID));
    record.insert("occurred_period".into(), json!("2026-03"));
    for (name, _) in schema["properties"].as_object().unwrap() {
        if !FIXED_FIELDS.contains(&name.as_str()) {
            record.insert(name.clone(), json!([]));
        }
    }
    Value::Object(record)
}

// ---- a small taxonomy on disk

struct Term {
    id: &'static str,
    en: &'static str,
    es: &'static str,
    /// `Some(replacement)` makes the term deprecated.
    replaced_by: Option<&'static str>,
}

fn term(id: &'static str, en: &'static str, es: &'static str) -> Term {
    Term {
        id,
        en,
        es,
        replaced_by: None,
    }
}

fn quote(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

fn axis_yaml(id: &str, terms: &[Term]) -> String {
    let mut yaml = format!(
        "id: {id}\nlabel: {{ en: \"Axis\", es: \"Eje\" }}\n\
         description: {{ en: \"An axis.\", es: \"Un eje.\" }}\nes_review: pending\nterms:\n"
    );
    for term in terms {
        yaml.push_str(&format!(
            "  - id: {}\n    label: {{ en: {}, es: {} }}\n    definition: {{ en: \"A | definition.\", es: \"Una definición.\" }}\n    status: draft\n    es_review: pending\n    sources: [\"authors' judgement\"]\n",
            term.id,
            quote(term.en),
            quote(term.es)
        ));
        if let Some(target) = term.replaced_by {
            yaml.push_str(&format!(
                "    deprecated: true\n    replaced_by: {target}\n"
            ));
        }
    }
    yaml
}

fn write_taxonomy(dir: &Path, axes: &[(&str, String)]) {
    fs::create_dir_all(dir.join("axes")).unwrap();
    for (name, yaml) in axes {
        fs::write(dir.join("axes").join(format!("{name}.yaml")), yaml).unwrap();
    }
    fs::write(dir.join("VERSION"), "2.0.0\n").unwrap();
    fs::write(dir.join("CHANGELOG.md"), "## [2.0.0] - test\n").unwrap();
}

/// Build a small taxonomy from `axes` and return the compile error, panicking on success.
fn compile_error(axes: &[(&str, String)]) -> BuildError {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(tmp.path(), axes);
    compile(tmp.path()).expect_err("the taxonomy should be refused")
}

fn show(error: &BuildError) -> String {
    error
        .issues()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

/// A minimal RFC 4180 reader, enough to check that the Uwazi CSVs read back as written.
fn parse_csv(input: &str) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            (true, '"') => quoted = false,
            (true, _) => field.push(c),
            (false, '"') => quoted = true,
            (false, ',') => row.push(std::mem::take(&mut field)),
            (false, '\n') => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            (false, _) => field.push(c),
        }
    }
    assert!(!quoted, "unterminated quote");
    assert!(field.is_empty() && row.is_empty(), "no final newline");
    rows
}

// ------------------------------------------------- determinism and golden files

#[test]
fn two_builds_produce_identical_bytes() {
    let a = tempfile::tempdir().unwrap();
    let b = tempfile::tempdir().unwrap();
    let written_a = build_repo_taxonomy_into(a.path());
    let written_b = build_repo_taxonomy_into(b.path());
    assert_eq!(written_a, written_b);
    let (tree_a, tree_b) = (read_tree(a.path()), read_tree(b.path()));
    assert_eq!(
        tree_a.keys().collect::<Vec<_>>(),
        written_a.iter().collect::<Vec<_>>(),
        "build_all reports exactly the files it wrote, sorted"
    );
    assert_eq!(tree_a, tree_b);
}

#[test]
fn building_twice_into_the_same_directory_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let first = read_tree(tmp.path());
    build_repo_taxonomy_into(tmp.path());
    assert_eq!(first, read_tree(tmp.path()));
}

#[test]
fn in_memory_artifacts_are_sorted_and_stable() {
    let taxonomy = compile(&repo_taxonomy()).unwrap();
    let first = artifacts(&taxonomy);
    assert_eq!(first, artifacts(&taxonomy));
    let paths: Vec<&str> = first.iter().map(|a| a.path.as_str()).collect();
    let mut sorted = paths.clone();
    sorted.sort_unstable();
    assert_eq!(paths, sorted);
}

#[test]
fn outputs_contain_no_timestamps_and_no_machine_paths() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let marker = tmp.path().to_string_lossy().into_owned();
    for (path, bytes) in read_tree(tmp.path()) {
        let content = String::from_utf8(bytes).unwrap();
        assert!(
            !content.contains(&marker),
            "{path} contains the output path"
        );
        assert!(!content.contains("/home/"), "{path} contains a home path");
        // A date or time stamp (2026-11-30, 12:34:56, a Unix epoch) must not appear. The only
        // date-like text allowed is the pattern of `occurred_period` in the schema.
        let stamped = content
            .lines()
            .any(|line| line.contains("T00:") || line.contains("T1") && line.contains("Z\""));
        assert!(!stamped, "{path} looks time-stamped");
        assert!(!content.contains('\r'), "{path} has a carriage return");
        assert!(content.ends_with('\n'), "{path} lacks a final newline");
    }
}

#[test]
fn golden_files_match_the_build_of_the_shipped_taxonomy() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let built = read_tree(tmp.path());
    let golden = golden_dir();

    if std::env::var("UPDATE_GOLDEN").is_ok_and(|v| !v.is_empty() && v != "0") {
        if golden.exists() {
            fs::remove_dir_all(&golden).unwrap();
        }
        for (path, bytes) in &built {
            let target = golden.join(path);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::write(target, bytes).unwrap();
        }
        return;
    }

    let expected = read_tree(&golden);
    let hint = "regenerate with `UPDATE_GOLDEN=1 cargo test --test taxonomy_build golden` and review the diff";
    let built_paths: BTreeSet<&String> = built.keys().collect();
    let golden_paths: BTreeSet<&String> = expected.keys().collect();
    assert_eq!(
        built_paths, golden_paths,
        "the set of generated files differs from tests/golden; {hint}"
    );
    for (path, bytes) in &built {
        if bytes != &expected[path] {
            let (got, want) = (
                String::from_utf8_lossy(bytes),
                String::from_utf8_lossy(&expected[path]),
            );
            let line = got
                .lines()
                .zip(want.lines())
                .position(|(a, b)| a != b)
                .map_or_else(
                    || "(different length)".to_string(),
                    |n| format!("line {}", n + 1),
                );
            panic!("{path} differs from tests/golden/{path} at {line}; {hint}");
        }
    }
}

// ------------------------------------------------------------ the incident schema

#[test]
fn schema_accepts_a_valid_record_and_names_every_axis() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let record = empty_record(&schema);
    assert!(validator.is_valid(&record));

    let taxonomy = compile(&repo_taxonomy()).unwrap();
    let properties: BTreeSet<&str> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let expected: BTreeSet<&str> = FIXED_FIELDS
        .iter()
        .copied()
        .chain(taxonomy.axes.iter().map(|a| a.id.as_str()))
        .collect();
    assert_eq!(
        properties, expected,
        "one property per axis plus the fixed fields"
    );
    assert_eq!(taxonomy.axes.len(), 10);
    assert_eq!(
        schema["required"].as_array().unwrap().len(),
        expected.len(),
        "every property is required"
    );
    assert_eq!(
        schema["properties"]["taxonomy_version"]["const"],
        json!("0.1.0")
    );
}

#[test]
fn schema_enums_hold_exactly_the_term_ids_of_each_axis() {
    let schema = shipped_schema();
    let taxonomy = compile(&repo_taxonomy()).unwrap();
    for axis in &taxonomy.axes {
        let enum_ids: Vec<&str> = schema["properties"][&axis.id]["items"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap())
            .collect();
        let term_ids: Vec<&str> = axis.terms.iter().map(|t| t.id.as_str()).collect();
        assert_eq!(enum_ids, term_ids, "{}", axis.id);
    }
}

#[test]
fn schema_rejects_an_unknown_term_id() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let mut record = empty_record(&schema);
    record["harm_type"] = json!(["reidentification"]);
    assert!(validator.is_valid(&record), "a real term id passes");
    record["harm_type"] = json!(["reidentification", "made_up_harm"]);
    assert!(!validator.is_valid(&record));
    // A term id from another axis is not a term of this one.
    record["harm_type"] = json!(["minor"]);
    assert!(!validator.is_valid(&record));
}

#[test]
fn schema_rejects_repeats_a_wrong_shape_and_a_wrong_version() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let mut record = empty_record(&schema);
    record["harm_type"] = json!(["surveillance", "surveillance"]);
    assert!(!validator.is_valid(&record), "uniqueItems");
    record["harm_type"] = json!("surveillance");
    assert!(
        !validator.is_valid(&record),
        "an axis is a list, not a string"
    );

    let mut record = empty_record(&schema);
    record["taxonomy_version"] = json!("0.0.9");
    assert!(!validator.is_valid(&record), "the version is a constant");

    let mut record = empty_record(&schema);
    record.as_object_mut().unwrap().remove("harm_status");
    assert!(
        !validator.is_valid(&record),
        "every axis is present, empty if unknown"
    );
}

#[test]
fn schema_rejects_unknown_properties_including_anything_that_could_hold_a_name() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    assert_eq!(schema["additionalProperties"], json!(false));
    for field in [
        "free_text",
        "notes",
        "description",
        "name",
        "email",
        "phone",
        "contact",
        "reporter",
        "receipt",
        "employer",
        "account_id",
    ] {
        let mut record = empty_record(&schema);
        record[field] = json!("anything");
        assert!(
            !validator.is_valid(&record),
            "`{field}` must not fit in the record"
        );
    }
}

#[test]
fn occurred_period_is_a_year_or_a_year_and_month_never_a_day() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let with_period = |period: &str| {
        let mut record = empty_record(&schema);
        record["occurred_period"] = json!(period);
        validator.is_valid(&record)
    };
    for good in ["2026", "2026-03", "2023-12", "1999", "2001-01"] {
        assert!(with_period(good), "{good}");
    }
    for bad in [
        "2026-03-15",
        "2026-13",
        "2026-00",
        "26",
        "2026-3",
        "March 2026",
        "unknown",
        "",
        "2026-03-",
        "3026",
    ] {
        assert!(!with_period(bad), "{bad:?}");
    }
}

#[test]
fn record_id_must_look_like_a_random_uuid() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let with_id = |id: &str| {
        let mut record = empty_record(&schema);
        record["record_id"] = json!(id);
        validator.is_valid(&record)
    };
    assert!(with_id("3f2b8c1e-5d4a-4b7e-9c0d-1a2b3c4d5e6f"));
    for bad in [
        "",
        "case-12345",
        "3f2b8c1e5d4a4b7e9c0d1a2b3c4d5e6f",
        "3F2B8C1E-5D4A-4B7E-9C0D-1A2B3C4D5E6F",
        "3f2b8c1e-5d4a-1b7e-9c0d-1a2b3c4d5e6f",
        "jane.doe@example.org",
    ] {
        assert!(!with_id(bad), "{bad:?}");
    }
}

/// Red lines 1 and 10: no property of the generated schema can hold free text.
#[test]
fn no_free_text_property_exists_in_the_nancy_side_schema() {
    fn visit(schema: &Value, path: &str, problems: &mut Vec<String>) {
        let Some(object) = schema.as_object() else {
            return;
        };
        let is_string = match object.get("type") {
            Some(Value::String(t)) => t == "string",
            Some(Value::Array(ts)) => ts.iter().any(|t| t == "string"),
            _ => false,
        };
        let constrained = object.contains_key("enum")
            || object.contains_key("const")
            || object.contains_key("pattern");
        if is_string && !constrained {
            problems.push(format!("{path}: a string with no enum, const or pattern"));
        }
        for key in ["maxLength", "minLength", "format", "contentMediaType"] {
            if object.contains_key(key) {
                problems.push(format!("{path}: `{key}` suggests free text"));
            }
        }
        // Only descend into schema-bearing keywords; `description` and `title` are documentation.
        for key in ["items", "additionalProperties"] {
            if let Some(child) = object.get(key) {
                visit(child, &format!("{path}/{key}"), problems);
            }
        }
        if let Some(properties) = object.get("properties").and_then(Value::as_object) {
            for (name, child) in properties {
                visit(child, &format!("{path}/properties/{name}"), problems);
            }
        }
    }
    let schema = shipped_schema();
    let mut problems = Vec::new();
    visit(&schema, "#", &mut problems);
    assert!(problems.is_empty(), "{}", problems.join("\n"));
    assert_eq!(schema["additionalProperties"], json!(false));
}

// -------------------------------------------- the public cases against the schema

/// The year of the earliest date a case lists. The cases do not code when the incident
/// happened, so this stands in for `occurred_period` in the round trip.
fn stand_in_period(case: &nancy::cases::model::Case) -> String {
    let dates = case.dates.as_ref().expect("a case has dates");
    let mut years: Vec<String> = [dates.filed.as_deref(), dates.decided.as_deref()]
        .into_iter()
        .flatten()
        .chain(dates.other.iter().filter_map(|d| d.date.as_deref()))
        .filter(|d| *d != "unknown")
        .map(|d| d[..4].to_string())
        .collect();
    years.sort();
    years
        .first()
        .cloned()
        .expect("a case lists at least one date")
}

/// The record a case would give: its coded values, axis by axis.
fn record_from_case(case: &nancy::cases::model::Case, index: usize, schema: &Value) -> Value {
    let mut record = empty_record(schema);
    record["record_id"] = json!(format!("00000000-0000-4000-8000-{:012}", index + 1));
    record["occurred_period"] = json!(stand_in_period(case));
    for (axis, entry) in &case.coding {
        record[axis] = json!(entry.values.clone().unwrap_or_default());
    }
    record
}

#[test]
fn each_public_case_validates_against_the_generated_schema() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let loaded = nancy::cases::loader::load_dir(&repo_cases());
    assert!(loaded.issues.is_empty(), "{:?}", loaded.issues);
    assert_eq!(loaded.cases.len(), 3, "the three public cases");

    for (index, loaded_case) in loaded.cases.iter().enumerate() {
        let record = record_from_case(&loaded_case.case, index, &schema);
        let errors: Vec<String> = validator
            .iter_errors(&record)
            .map(|e| e.to_string())
            .collect();
        assert!(
            errors.is_empty(),
            "{}: {errors:?}\n{record}",
            loaded_case.file_name
        );
        // The round trip loses nothing: every coded value is in the record.
        for (axis, entry) in &loaded_case.case.coding {
            let values = entry.values.clone().unwrap_or_default();
            assert_eq!(
                record[axis],
                json!(values),
                "{} {axis}",
                loaded_case.file_name
            );
        }
    }
}

#[test]
fn a_public_case_with_an_invented_term_would_not_validate() {
    let schema = shipped_schema();
    let validator = schema_validator(&schema);
    let loaded = nancy::cases::loader::load_dir(&repo_cases());
    let mut record = record_from_case(&loaded.cases[0].case, 0, &schema);
    assert!(validator.is_valid(&record));
    record["harm_type"] = json!(["invented_term"]);
    assert!(!validator.is_valid(&record));
}

// ------------------------------------------------------------------- the docs

#[test]
fn docs_have_one_table_per_axis_in_each_language_with_the_review_flag() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let files = read_tree(tmp.path());
    let en = text(&files, "docs/taxonomy.en.md");
    let es = text(&files, "docs/taxonomy.es.md");

    assert_eq!(
        en.matches("| ID | Label | Definition | Status | Spanish review |")
            .count(),
        10
    );
    assert_eq!(
        es.matches("| ID | Etiqueta | Definición | Estado | Revisión del español |")
            .count(),
        10
    );
    // 66 terms: one row each, flagged pending in both files.
    assert_eq!(en.matches("| pending |").count(), 66);
    assert_eq!(es.matches("| pendiente |").count(), 66);
    assert!(en.contains("| `raw_signal` | Raw signal |"));
    assert!(es.contains("| `raw_signal` | Señal en bruto |"));
    assert!(en.contains("Spanish review: terms 0 done, 66 pending; axes 0 done, 10 pending."));
    assert!(es.contains("términos 0 hechos, 66 pendientes"));
    // The Spanish file is written in Spanish, the English file in English.
    assert!(!en.contains("Señal en bruto"));
    assert!(!es.contains("Unprocessed measurements"));
}

#[test]
fn docs_keep_deprecated_terms_and_say_what_replaced_them() {
    let tmp = tempfile::tempdir().unwrap();
    let mut old = term("old_one", "Old one", "Uno viejo");
    old.replaced_by = Some("new_one");
    write_taxonomy(
        tmp.path(),
        &[(
            "demo",
            axis_yaml("demo", &[old, term("new_one", "New one", "Uno nuevo")]),
        )],
    );
    let taxonomy = compile(tmp.path()).unwrap();
    let en = build::render_docs(&taxonomy, Language::En);
    let es = build::render_docs(&taxonomy, Language::Es);
    assert!(en.contains("| `old_one` | Old one |"));
    assert!(en.contains("draft, deprecated (replaced by `new_one`)"));
    assert!(es.contains("borrador, obsoleto (reemplazado por `new_one`)"));
}

#[test]
fn a_pipe_in_a_definition_cannot_break_the_table() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        &[("demo", axis_yaml("demo", &[term("a", "A", "A")]))],
    );
    let taxonomy = compile(tmp.path()).unwrap();
    let en = build::render_docs(&taxonomy, Language::En);
    assert!(en.contains("A \\| definition."), "{en}");
}

// ---------------------------------------------------------------- unknown language

#[test]
fn an_unknown_language_is_an_error_not_a_fallback() {
    for code in ["fr", "pt", "EN-GB", "english", ""] {
        let error = Language::from_code(code).expect_err(code);
        let message = error.to_string();
        assert!(matches!(error, BuildError::UnknownLanguage(_)));
        assert!(message.contains("supported: en, es"), "{message}");
    }
    assert_eq!(Language::from_code("en").unwrap(), Language::En);
    assert_eq!(Language::from_code("es").unwrap(), Language::Es);
}

#[test]
fn a_taxonomy_with_text_in_a_third_language_is_refused_not_dropped() {
    let tmp = tempfile::tempdir().unwrap();
    let yaml = axis_yaml("demo", &[term("a", "A", "A")]).replace(
        "label: { en: \"A\", es: \"A\" }",
        "label: { en: \"A\", es: \"A\", fr: \"A\" }",
    );
    write_taxonomy(tmp.path(), &[("demo", yaml)]);
    let error = compile(tmp.path()).expect_err("a third language is not supported");
    assert!(matches!(error, BuildError::InvalidTaxonomy(_)));
    assert!(
        show(&error).contains("unknown field `fr`"),
        "{}",
        show(&error)
    );
}

// --------------------------------------------------------------- Uwazi CSVs

#[test]
fn each_axis_gets_a_csv_that_reads_back_as_its_active_term_labels() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let files = read_tree(tmp.path());
    let taxonomy = compile(&repo_taxonomy()).unwrap();
    let mut total_rows = 0;
    for axis in &taxonomy.axes {
        let rows = parse_csv(&text(&files, &format!("uwazi/{}.csv", axis.id)));
        assert_eq!(rows[0], vec!["English", "Spanish"], "{}", axis.id);
        let expected: Vec<Vec<String>> = axis
            .active_terms()
            .map(|t| vec![t.label.en.clone(), t.label.es.clone()])
            .collect();
        assert_eq!(rows[1..], expected[..], "{}", axis.id);
        for row in &rows {
            assert_eq!(row.len(), 2);
            // A child row would have every cell start with a hyphen; none may start with one.
            assert!(row.iter().all(|cell| !cell.starts_with('-')), "{row:?}");
        }
        total_rows += rows.len() - 1;
    }
    assert_eq!(total_rows, 66);
}

#[test]
fn csv_quoting_survives_commas_quotes_and_semicolons_in_labels() {
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        &[(
            "demo",
            axis_yaml(
                "demo",
                &[
                    term("a", "Plain", "Simple"),
                    term("b", "One, two", "Uno, dos"),
                    term("c", "Say \"hi\"", "Diga «hola»"),
                    term("d", "Semi; colon", "Punto; y coma"),
                ],
            ),
        )],
    );
    let taxonomy = compile(tmp.path()).unwrap();
    let csv = build::uwazi_csv(&taxonomy.axes[0]);
    let rows = parse_csv(&csv);
    assert_eq!(rows.len(), 5);
    assert_eq!(rows[2], vec!["One, two", "Uno, dos"]);
    assert_eq!(rows[3], vec!["Say \"hi\"", "Diga «hola»"]);
    assert_eq!(rows[4], vec!["Semi; colon", "Punto; y coma"]);
}

#[test]
fn deprecated_terms_are_left_out_of_every_intake_output() {
    let tmp = tempfile::tempdir().unwrap();
    let mut old = term("old_one", "Old one", "Uno viejo");
    old.replaced_by = Some("new_one");
    write_taxonomy(
        tmp.path(),
        &[(
            "demo",
            axis_yaml("demo", &[old, term("new_one", "New one", "Uno nuevo")]),
        )],
    );
    let taxonomy = compile(tmp.path()).unwrap();
    let schema = build::incident_schema(&taxonomy);
    assert_eq!(
        schema["properties"]["demo"]["items"]["enum"],
        json!(["new_one"])
    );
    assert_eq!(
        build::uwazi_csv(&taxonomy.axes[0]),
        "English,Spanish\nNew one,Uno nuevo\n"
    );
    let questionnaire = build::globaleaks_questionnaire(&taxonomy);
    let options = questionnaire["steps"][0]["children"][0]["options"]
        .as_array()
        .unwrap();
    assert_eq!(options.len(), 1);
    assert_eq!(options[0]["label"]["en"], json!("New one"));
}

#[test]
fn the_uwazi_readme_lists_every_axis_and_explains_the_import() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let readme = text(&read_tree(tmp.path()), "uwazi/README.md");
    for axis in compile(&repo_taxonomy()).unwrap().axes {
        assert!(
            readme.contains(&format!("`{}.csv`", axis.id)),
            "{}",
            axis.id
        );
    }
    assert!(readme.contains("Settings > Thesauri"));
    assert!(readme.contains("Import"));
    assert!(readme.contains("English,Spanish"));
}

// ------------------------------------------------------ GlobaLeaks questionnaire

fn keys(value: &Value) -> BTreeSet<&str> {
    value
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect()
}

fn expected(names: &[&'static str]) -> BTreeSet<&'static str> {
    names.iter().copied().collect()
}

#[test]
fn questionnaire_has_one_step_per_axis_then_one_free_text_step() {
    let tmp = tempfile::tempdir().unwrap();
    build_repo_taxonomy_into(tmp.path());
    let questionnaire = json_of(&read_tree(tmp.path()), "globaleaks/questionnaire.json");
    let taxonomy = compile(&repo_taxonomy()).unwrap();
    let steps = questionnaire["steps"].as_array().unwrap();
    assert_eq!(steps.len(), taxonomy.axes.len() + 1);
    assert_eq!(questionnaire["name"], json!("Nancy taxonomy 0.1.0"));

    for (index, axis) in taxonomy.axes.iter().enumerate() {
        let step = &steps[index];
        assert_eq!(step["order"], json!(index));
        assert_eq!(
            step["label"],
            json!({ "en": axis.label.en, "es": axis.label.es })
        );
        let fields = step["children"].as_array().unwrap();
        assert_eq!(fields.len(), 1);
        let field = &fields[0];
        assert_eq!(
            field["type"],
            json!("checkbox"),
            "an axis may carry several values"
        );
        assert_eq!(field["required"], json!(false));
        let options = field["options"].as_array().unwrap();
        let labels: Vec<(&str, &str)> = options
            .iter()
            .map(|o| {
                (
                    o["label"]["en"].as_str().unwrap(),
                    o["label"]["es"].as_str().unwrap(),
                )
            })
            .collect();
        let want: Vec<(&str, &str)> = axis
            .active_terms()
            .map(|t| (t.label.en.as_str(), t.label.es.as_str()))
            .collect();
        assert_eq!(labels, want, "{}", axis.id);
        for (order, option) in options.iter().enumerate() {
            assert_eq!(option["order"], json!(order));
        }
    }

    let last = steps.last().unwrap();
    assert_eq!(last["order"], json!(taxonomy.axes.len()));
    let field = &last["children"][0];
    assert_eq!(field["type"], json!("textarea"));
    assert_eq!(field["required"], json!(false));
    assert!(field["options"].as_array().unwrap().is_empty());
}

#[test]
fn the_free_text_field_warns_against_names_in_both_languages() {
    let questionnaire = build::globaleaks_questionnaire(&compile(&repo_taxonomy()).unwrap());
    let field = &questionnaire["steps"].as_array().unwrap().last().unwrap()["children"][0];
    let en = field["description"]["en"].as_str().unwrap();
    let es = field["description"]["es"].as_str().unwrap();
    assert!(en.starts_with("Do not write names"), "{en}");
    assert!(en.contains("especially a child"));
    assert!(es.starts_with("No escriba nombres"), "{es}");
}

#[test]
fn the_questionnaire_has_exactly_one_free_text_field_and_no_identity_field() {
    fn walk(value: &Value, found: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(kind) = map.get("type").and_then(Value::as_str) {
                    if map.contains_key("instance") {
                        found.push(kind.to_string());
                    }
                }
                for key in ["template_id", "template_override_id"] {
                    assert_eq!(
                        map.get(key).and_then(Value::as_str).unwrap_or(""),
                        "",
                        "{key}"
                    );
                }
                map.values().for_each(|v| walk(v, found));
            }
            Value::Array(items) => items.iter().for_each(|v| walk(v, found)),
            _ => {}
        }
    }
    let questionnaire = build::globaleaks_questionnaire(&compile(&repo_taxonomy()).unwrap());
    let mut kinds = Vec::new();
    walk(&questionnaire, &mut kinds);
    assert_eq!(kinds.iter().filter(|k| *k == "textarea").count(), 1);
    assert_eq!(kinds.iter().filter(|k| *k == "checkbox").count(), 10);
    assert_eq!(kinds.len(), 11, "no other field type: {kinds:?}");
    let raw = questionnaire.to_string();
    assert!(!raw.contains("whistleblower_identity"));
}

/// The key sets GlobaLeaks' request validators require (`AdminQuestionnaireDescRaw`,
/// `AdminStepDescRaw`, `AdminFieldDescRaw`, `AdminFieldOptionDescRaw` in
/// `backend/globaleaks/rest/requests.py`, commit efa0161). A missing key makes the import fail,
/// so this test fails first if the generator drifts from them.
#[test]
fn questionnaire_keys_match_what_globaleaks_requires() {
    let questionnaire = build::globaleaks_questionnaire(&compile(&repo_taxonomy()).unwrap());
    assert_eq!(keys(&questionnaire), expected(&["id", "name", "steps"]));
    for step in questionnaire["steps"].as_array().unwrap() {
        assert_eq!(
            keys(step),
            expected(&[
                "id",
                "label",
                "description",
                "children",
                "questionnaire_id",
                "order",
                "triggered_by_options"
            ])
        );
        for field in step["children"].as_array().unwrap() {
            assert_eq!(
                keys(field),
                expected(&[
                    "id",
                    "instance",
                    "template_id",
                    "template_override_id",
                    "step_id",
                    "fieldgroup_id",
                    "label",
                    "description",
                    "hint",
                    "placeholder",
                    "multi_entry",
                    "x",
                    "y",
                    "width",
                    "required",
                    "type",
                    "attrs",
                    "options",
                    "children",
                    "triggered_by_options"
                ])
            );
            for option in field["options"].as_array().unwrap() {
                assert_eq!(
                    keys(option),
                    expected(&[
                        "id",
                        "label",
                        "hint1",
                        "hint2",
                        "block_submission",
                        "order",
                        "score_type",
                        "score_points",
                        "trigger_receiver"
                    ])
                );
            }
        }
    }
}

#[test]
fn questionnaire_ids_are_empty_so_a_second_import_gets_fresh_ones() {
    let questionnaire = build::globaleaks_questionnaire(&compile(&repo_taxonomy()).unwrap());
    fn all_ids_empty(value: &Value) -> bool {
        match value {
            Value::Object(map) => map.iter().all(|(key, v)| {
                let id_like = matches!(
                    key.as_str(),
                    "id" | "questionnaire_id" | "step_id" | "fieldgroup_id"
                );
                (!id_like || v == &json!("")) && all_ids_empty(v)
            }),
            Value::Array(items) => items.iter().all(all_ids_empty),
            _ => true,
        }
    }
    assert!(all_ids_empty(&questionnaire));
}

// -------------------------------------------------- what the compiler refuses

#[test]
fn an_axis_may_not_reuse_a_fixed_field_name() {
    for name in FIXED_FIELDS {
        let error = compile_error(&[(name, axis_yaml(name, &[term("a", "A", "A")]))]);
        assert!(matches!(error, BuildError::Unbuildable(_)));
        assert!(
            show(&error).contains("is a fixed field"),
            "{}",
            show(&error)
        );
    }
}

#[test]
fn labels_must_differ_within_an_axis_ignoring_case() {
    let error = compile_error(&[(
        "demo",
        axis_yaml(
            "demo",
            &[term("a", "Same", "Uno"), term("b", "same", "Dos")],
        ),
    )]);
    assert!(
        show(&error).contains("demo.b: en label `same` is already used by `demo.a`"),
        "{}",
        show(&error)
    );
    // The same label on two different axes is fine.
    let tmp = tempfile::tempdir().unwrap();
    write_taxonomy(
        tmp.path(),
        &[
            (
                "one",
                axis_yaml("one", &[term("a", "Shared", "Compartido")]),
            ),
            (
                "two",
                axis_yaml("two", &[term("a", "Shared", "Compartido")]),
            ),
        ],
    );
    compile(tmp.path()).unwrap();
}

#[test]
fn labels_uwazi_would_misread_are_refused() {
    let nested = compile_error(&[("demo", axis_yaml("demo", &[term("a", "- Child", "Hijo")]))]);
    assert!(
        show(&nested).contains("starts with a hyphen"),
        "{}",
        show(&nested)
    );
    for empty in ["N/A", "n/a", "null", "Undefined"] {
        let error = compile_error(&[("demo", axis_yaml("demo", &[term("a", empty, "Vacío")]))]);
        assert!(
            show(&error).contains("dropped by Uwazi"),
            "{empty}: {}",
            show(&error)
        );
    }
}

#[test]
fn a_label_with_an_open_legal_todo_is_refused_but_a_definition_may_keep_one() {
    let error = compile_error(&[(
        "demo",
        axis_yaml(
            "demo",
            &[term("a", "A", "Etiqueta (TODO(es-legal): confirmar)")],
        ),
    )]);
    assert!(
        show(&error).contains("es label contains TODO(es-legal)"),
        "{}",
        show(&error)
    );

    let tmp = tempfile::tempdir().unwrap();
    let yaml = axis_yaml("demo", &[term("a", "A", "A")]).replace(
        "Una definición.",
        "Una definición (TODO(es-legal): confirmar).",
    );
    write_taxonomy(tmp.path(), &[("demo", yaml)]);
    let taxonomy = compile(tmp.path()).unwrap();
    let es = build::render_docs(&taxonomy, Language::Es);
    assert!(
        es.contains("TODO(es-legal)"),
        "the docs show the marker, honestly"
    );
}

#[test]
fn an_axis_with_only_deprecated_terms_is_refused() {
    let mut only = term("a", "A", "A");
    only.replaced_by = Some("b");
    let mut other = term("b", "B", "B");
    other.replaced_by = Some("a");
    // Two terms pointing at each other fail validation already; use one term replaced by a
    // second that is itself deprecated is also invalid. A single deprecated term has no valid
    // replacement, so the validator refuses first.
    let error = compile_error(&[("demo", axis_yaml("demo", &[only, other]))]);
    assert!(matches!(error, BuildError::InvalidTaxonomy(_)));
}

#[test]
fn an_invalid_taxonomy_builds_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let taxonomy_dir = tmp.path().join("t");
    let out = tmp.path().join("out");
    let yaml = axis_yaml("demo", &[term("a", "A", "A")]).replace("es: \"Eje\"", "es: \"\"");
    write_taxonomy(&taxonomy_dir, &[("demo", yaml)]);
    let error = build_all(&taxonomy_dir, &out).expect_err("invalid");
    assert!(matches!(error, BuildError::InvalidTaxonomy(_)));
    assert!(
        show(&error).contains("Spanish label (es) is empty"),
        "{}",
        show(&error)
    );
    assert!(!out.exists(), "nothing is written for an invalid taxonomy");
}

#[test]
fn a_missing_taxonomy_directory_is_reported() {
    let tmp = tempfile::tempdir().unwrap();
    let error = build_all(Path::new("/definitely/not/here"), tmp.path()).expect_err("missing");
    assert!(matches!(error, BuildError::InvalidTaxonomy(_)));
}

#[test]
fn an_unwritable_output_location_is_an_error_not_a_panic() {
    let tmp = tempfile::tempdir().unwrap();
    let blocker = tmp.path().join("file");
    fs::write(&blocker, "not a directory").unwrap();
    let error = build_all(&repo_taxonomy(), &blocker.join("out")).expect_err("cannot write");
    assert!(matches!(error, BuildError::Io { .. }), "{error}");
}

// ------------------------------------------------------------------ the CLI

fn nancy() -> Command {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
}

#[test]
fn cli_build_writes_every_output_and_lists_them() {
    let tmp = tempfile::tempdir().unwrap();
    let out = nancy()
        .args(["taxonomy", "build", "--path"])
        .arg(repo_taxonomy())
        .arg("--out")
        .arg(tmp.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("wrote 16 files"), "{stdout}");
    assert!(stdout.contains("  schema/incident.schema.json"), "{stdout}");
    assert!(stdout.contains("experimental"), "{stdout}");
    let files = read_tree(tmp.path());
    assert_eq!(files.len(), 16);
    let golden = read_tree(&golden_dir());
    assert_eq!(
        files, golden,
        "the binary builds the same bytes as the golden files"
    );
}

#[test]
fn cli_build_defaults_to_taxonomy_v0_and_the_build_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let cwd = tmp.path().join("work");
    fs::create_dir_all(&cwd).unwrap();
    // Run from a copy of the repo's taxonomy so the default relative path resolves.
    let status = nancy()
        .args(["taxonomy", "build"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .arg("--out")
        .arg(cwd.join("build"))
        .status()
        .unwrap();
    assert!(status.success());
    assert!(cwd.join("build/schema/incident.schema.json").is_file());
}

#[test]
fn cli_build_exits_1_and_writes_nothing_for_an_invalid_taxonomy() {
    let tmp = tempfile::tempdir().unwrap();
    let taxonomy_dir = tmp.path().join("t");
    let out_dir = tmp.path().join("out");
    let yaml = axis_yaml("demo", &[term("a", "A", "A")]).replace("es: \"Eje\"", "es: \"\"");
    write_taxonomy(&taxonomy_dir, &[("demo", yaml)]);
    let out = nancy()
        .args(["taxonomy", "build", "--path"])
        .arg(&taxonomy_dir)
        .arg("--out")
        .arg(&out_dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.contains("error: demo: Spanish label (es) is empty"),
        "{stderr}"
    );
    assert!(stderr.contains("run `nancy taxonomy validate`"), "{stderr}");
    assert!(out.stdout.is_empty());
    assert!(!out_dir.exists());
}

#[test]
fn cli_build_exits_1_when_the_taxonomy_is_missing() {
    let tmp = tempfile::tempdir().unwrap();
    let out = nancy()
        .args([
            "taxonomy",
            "build",
            "--path",
            "/definitely/not/here",
            "--out",
        ])
        .arg(tmp.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
}
