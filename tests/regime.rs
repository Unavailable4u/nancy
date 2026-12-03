// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests for the Chile regime map and `nancy regime ...` (Patch 17).
//!
//! The first groups use a tiny synthetic taxonomy and map, and break one rule at a time. The last
//! groups check the shipped `regime/` and run the compiled binary. Nothing uses the network.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use nancy::regime::build::{build, BuildError};
use nancy::regime::validate::{conclusive_wording, is_chamber_url, validate_path};

// ---------------------------------------------------------------- fixtures

const AXIS: &str = r#"id: AXIS
label: { en: "Axis", es: "Eje" }
description: { en: "An axis.", es: "Un eje." }
es_review: pending
terms:
  - id: TERM
    label: { en: "Term label", es: "Etiqueta del término" }
    definition: { en: "A definition.", es: "Una definición." }
    status: draft
    es_review: pending
    sources: ["authors' judgement"]
"#;

fn taxonomy(dir: &Path) {
    fs::create_dir_all(dir.join("axes")).unwrap();
    fs::write(dir.join("VERSION"), "9.9.9\n").unwrap();
    fs::write(dir.join("CHANGELOG.md"), "# Changelog\n").unwrap();
    for (axis, term) in [
        ("regime", "r1"),
        ("harm_type", "h1"),
        ("data_layer", "d1"),
        ("context", "c1"),
    ] {
        fs::write(
            dir.join("axes").join(format!("{axis}.yaml")),
            AXIS.replace("AXIS", axis).replace("TERM", term),
        )
        .unwrap();
    }
}

const UNREVIEWED: &str = "review:\n      state: unreviewed";
const REVIEWED: &str =
    "review:\n      state: reviewed\n      by: lawyer\n      date: \"2026-12-20\"";

const INSTRUMENTS: &str = r#"es_review: pending
instruments:
  - id: law_a
    regime_term: r1
    kind: statute
    citation: "Ley 1"
    title: { en: "Law A", es: "Ley A" }
    status: in_force
    scheduled_change:
      date: "2027-01-01"
      what: { en: "It changes.", es: "Cambia." }
    as_of: "2026-12-03"
    sources:
      - { url: "https://example.org/law-a", kind: primary, note: "text", retrieved: "2026-12-03" }
    review:
      state: unreviewed
  - id: bill_b
    kind: bill
    citation: "Boletín 2"
    title: { en: "Bill B", es: "Proyecto B" }
    status: in_progress
    BILL_VERIFY
    as_of: "2026-12-03"
    sources:
      - { url: "https://example.org/bill-b", kind: primary, retrieved: "2026-12-03" }
    review:
      state: unreviewed
"#;

const TIMELINE: &str = r#"es_review: pending
events:
  - id: ev_a
    date: "2027-01-01"
    kind: scheduled
    instruments: [law_a]
    text: { en: "Law A changes.", es: "La Ley A cambia." }
    as_of: "2026-12-03"
    sources:
      - { url: "https://example.org/law-a", kind: primary, retrieved: "2026-12-03" }
    review:
      state: unreviewed
"#;

const COVERAGE: &str = r#"es_review: pending
rows:
  - id: row_a
    title: { en: "Row A <b>", es: "Fila A" }
    harm_types: [h1]
    data_layers: [d1]
    contexts: [c1]
    plausibly_covered_by:
      - instrument: law_a
        why: { en: "Subject match.", es: "Coincidencia de materia." }
    gaps:
      - id: gap_a
        kind: question
        text: { en: "Which rule applies?", es: "¿Qué norma se aplica?" }
    as_of: "2026-12-03"
    sources:
      - { url: "https://example.org/law-a", kind: primary, retrieved: "2026-12-03" }
    review:
      state: unreviewed
"#;

const NO_VERIFY: &str = "status_verified_on: null";
const VERIFIED: &str =
    "status_verified_on: \"2026-12-05\"\n    status_verified_url: \"https://www.camara.cl/bill\"";

struct Fixture {
    root: tempfile::TempDir,
    instruments: String,
    timeline: String,
    coverage: String,
}

impl Fixture {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        taxonomy(&root.path().join("tax"));
        Fixture {
            root,
            instruments: INSTRUMENTS.replace("BILL_VERIFY", NO_VERIFY),
            timeline: TIMELINE.to_string(),
            coverage: COVERAGE.to_string(),
        }
    }
    fn tax(&self) -> std::path::PathBuf {
        self.root.path().join("tax")
    }
    fn dir(&self) -> std::path::PathBuf {
        self.root.path().join("regime")
    }
    fn write(&self) {
        fs::create_dir_all(self.dir()).unwrap();
        fs::write(self.dir().join("instruments.yaml"), &self.instruments).unwrap();
        fs::write(self.dir().join("timeline.yaml"), &self.timeline).unwrap();
        fs::write(self.dir().join("coverage.yaml"), &self.coverage).unwrap();
    }
    fn problems(&self) -> Vec<String> {
        self.write();
        validate_path(&self.dir(), &self.tax())
            .issues
            .iter()
            .map(ToString::to_string)
            .collect()
    }
    /// Mark every row of one text as reviewed (the bill needs `verified` as well).
    fn review_all(&mut self) {
        let mark = |text: &str| text.replace(UNREVIEWED, REVIEWED);
        self.instruments = mark(&self.instruments.replace(NO_VERIFY, VERIFIED));
        self.timeline = mark(&self.timeline);
        self.coverage = mark(&self.coverage);
    }
}

fn only_problem(fixture: &Fixture, needle: &str) {
    let problems = fixture.problems();
    assert!(
        problems.iter().any(|p| p.contains(needle)),
        "expected a problem containing {needle:?}, got {problems:#?}"
    );
}

// ---------------------------------------------------------------- the rules

#[test]
fn the_fixture_is_valid_unreviewed_and_reviewed() {
    let mut f = Fixture::new();
    assert_eq!(f.problems(), Vec::<String>::new());
    f.review_all();
    assert_eq!(f.problems(), Vec::<String>::new());
}

#[test]
fn a_row_needs_a_primary_source_or_an_official_summary() {
    let mut f = Fixture::new();
    f.coverage = f.coverage.replace("kind: primary", "kind: secondary");
    only_problem(&f, "needs a primary source or an official summary");
}

#[test]
fn an_official_summary_alone_passes_unreviewed_but_not_reviewed() {
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("kind: primary", "kind: official_summary");
    assert_eq!(f.problems(), Vec::<String>::new());
    f.review_all();
    only_problem(&f, "a reviewed row needs a primary source");
}

#[test]
fn addresses_and_dates_are_checked() {
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("https://example.org/law-a", "http://example.org/law-a");
    only_problem(&f, "must be https");
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("as_of: \"2026-12-03\"", "as_of: \"3 Dec 2026\"");
    only_problem(&f, "as_of must be a date");
    let mut f = Fixture::new();
    f.timeline = f
        .timeline
        .replace("date: \"2027-01-01\"", "date: \"2027-13-01\"");
    only_problem(&f, "date must be a date");
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("retrieved: \"2026-12-03\"", "retrieved: \"2026-12-09\"");
    only_problem(&f, "retrieved is after the as-of date");
}

#[test]
fn ids_are_checked_against_the_taxonomy_and_each_other() {
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("harm_types: [h1]", "harm_types: [h1, nope]");
    only_problem(&f, "'nope' is not a term of the taxonomy's harm_type axis");
    let mut f = Fixture::new();
    f.instruments = f
        .instruments
        .replace("regime_term: r1", "regime_term: nope");
    only_problem(&f, "is not a term of the taxonomy's regime axis");
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("instrument: law_a", "instrument: law_zzz");
    only_problem(&f, "unknown instrument 'law_zzz'");
    let mut f = Fixture::new();
    f.timeline = f
        .timeline
        .replace("instruments: [law_a]", "instruments: []");
    only_problem(&f, "at least one instrument");
    let mut f = Fixture::new();
    f.instruments = f.instruments.replace("id: bill_b", "id: law_a");
    only_problem(&f, "duplicate id 'law_a'");
}

#[test]
fn every_kind_of_incident_needs_a_row() {
    let mut f = Fixture::new();
    f.coverage = f.coverage.replace("harm_types: [h1]", "harm_types: []");
    only_problem(
        &f,
        "harm_type.h1: no coverage row names this kind of incident",
    );
}

#[test]
fn a_scheduled_change_must_be_on_the_timeline() {
    let mut f = Fixture::new();
    f.timeline = f
        .timeline
        .replace("date: \"2027-01-01\"", "date: \"2027-02-02\"");
    only_problem(&f, "scheduled change on 2027-01-01 has no timeline event");
}

#[test]
fn kind_and_status_must_agree() {
    let mut f = Fixture::new();
    f.instruments = f
        .instruments
        .replace("status: in_progress", "status: in_force");
    only_problem(&f, "does not fit kind bill");
}

#[test]
fn text_must_be_in_both_languages() {
    let mut f = Fixture::new();
    f.coverage = f.coverage.replace("es: \"Fila A\"", "es: \"  \"");
    only_problem(&f, "the Spanish text is empty");
}

#[test]
fn legal_conclusions_are_refused_in_both_languages() {
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("Which rule applies?", "This practice is illegal.");
    only_problem(&f, "states a legal conclusion");
    let mut f = Fixture::new();
    f.coverage = f
        .coverage
        .replace("¿Qué norma se aplica?", "Existe un vacío legal.");
    only_problem(&f, "states a legal conclusion");
}

#[test]
fn the_wording_check_matches_whole_words() {
    assert_eq!(
        conclusive_wording("The company violates article 1."),
        Some("violates")
    );
    assert_eq!(
        conclusive_wording("No está regulado en la ley."),
        Some("no está regulad")
    );
    // Not flagged: a longer word, a question, a plain description of a source.
    assert_eq!(conclusive_wording("It is legally relevant."), None);
    assert_eq!(conclusive_wording("The Court found a violation?"), None);
    assert_eq!(conclusive_wording("Which body hears a complaint?"), None);
    assert_eq!(conclusive_wording("La norma regula el tratamiento."), None);
}

// ---------------------------------------------------------------- review

#[test]
fn a_review_is_a_lawyer_a_date_and_nothing_else() {
    let mut f = Fixture::new();
    f.review_all();
    f.coverage = f.coverage.replace("by: lawyer", "by: Maria Perez");
    only_problem(&f, "needs review.by: lawyer");

    let mut f = Fixture::new();
    f.review_all();
    f.coverage = f
        .coverage
        .replace("date: \"2026-12-20\"", "date: \"2026-12-01\"");
    only_problem(&f, "the review date is before the as-of date");

    let mut f = Fixture::new();
    f.coverage = f.coverage.replace(
        UNREVIEWED,
        "review:\n      state: unreviewed\n      by: lawyer",
    );
    only_problem(&f, "must not name a reviewer");
}

#[test]
fn a_reviewed_row_has_no_open_items_and_has_seen_its_primary_source() {
    let mut f = Fixture::new();
    f.review_all();
    f.coverage = f.coverage.replace(
        "    review:",
        "    open_items: [\"check this\"]\n    review:",
    );
    only_problem(&f, "still has open items");

    let mut f = Fixture::new();
    f.review_all();
    f.coverage = f
        .coverage
        .replace("retrieved: \"2026-12-03\"", "retrieved: null");
    only_problem(&f, "has not been seen (retrieved is null)");
}

#[test]
fn a_reviewed_row_cannot_rest_on_an_unreviewed_instrument() {
    let mut f = Fixture::new();
    f.review_all();
    // Put the instrument back to unreviewed: the event and the row that rest on it must fail.
    f.instruments = f.instruments.replacen(REVIEWED, UNREVIEWED, 1);
    only_problem(&f, "event.ev_a: reviewed, but instrument 'law_a' is not");
    only_problem(&f, "row.row_a: reviewed, but instrument 'law_a' is not");
}

#[test]
fn a_reviewed_bill_needs_its_status_read_on_the_chambers_site() {
    let mut f = Fixture::new();
    f.review_all();
    f.instruments = f.instruments.replace(VERIFIED, NO_VERIFY);
    only_problem(
        &f,
        "a reviewed bill needs status_verified_on and status_verified_url",
    );

    let mut f = Fixture::new();
    f.review_all();
    f.instruments = f
        .instruments
        .replace("https://www.camara.cl/bill", "https://example.org/bill");
    only_problem(&f, "must be an https address on camara.cl");

    let mut f = Fixture::new();
    f.instruments = f.instruments.replacen(
        "as_of: \"2026-12-03\"",
        "status_verified_on: \"2026-12-05\"\n    as_of: \"2026-12-03\"",
        1,
    );
    only_problem(&f, "are for bills only");
    assert!(is_chamber_url("https://www.camara.cl/x?y=1"));
    assert!(!is_chamber_url("https://notcamara.cl/x"));
    assert!(!is_chamber_url("https://camara.cl.evil.example/x"));
}

// ---------------------------------------------------------------- build

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap()
}

#[test]
fn a_published_build_holds_reviewed_rows_only() {
    let mut f = Fixture::new();
    f.review_all();
    // Only the instrument and the event stay reviewed; the row is withdrawn from review.
    f.coverage = f.coverage.replace(REVIEWED, UNREVIEWED);
    f.write();
    let out = f.root.path().join("out");
    let built = build(&f.dir(), &f.tax(), &out, false).unwrap();
    assert_eq!(built.included.instruments, 2);
    assert_eq!(built.included.events, 1);
    assert_eq!(built.included.rows, 0);
    assert_eq!(built.withheld, 1);
    let page = read(&out.join("index.en.html"));
    assert!(page.contains("Law A") && !page.contains("Row A"));
    let json: serde_json::Value = serde_json::from_str(&read(&out.join("regime.json"))).unwrap();
    assert_eq!(json["publishable"], true);
    assert_eq!(json["withheld_unreviewed_rows"], 1);
    assert_eq!(json["coverage"].as_array().unwrap().len(), 0);
}

#[test]
fn nothing_unreviewed_reaches_a_published_build() {
    let f = Fixture::new();
    f.write();
    let out = f.root.path().join("out");
    let built = build(&f.dir(), &f.tax(), &out, false).unwrap();
    assert_eq!(built.included.total(), 0);
    assert_eq!(built.withheld, 4);
    for name in ["index.en.html", "index.es.html", "regime.json"] {
        let text = read(&out.join(name));
        for secret in [
            "Law A",
            "Ley A",
            "Bill B",
            "Which rule applies",
            "example.org",
        ] {
            assert!(!text.contains(secret), "{name} leaks {secret}");
        }
    }
    assert!(read(&out.join("index.en.html")).contains("Nothing is published yet"));
}

#[test]
fn a_draft_has_every_row_other_names_and_a_banner() {
    let f = Fixture::new();
    f.write();
    let out = f.root.path().join("out");
    let built = build(&f.dir(), &f.tax(), &out, true).unwrap();
    assert!(built.draft);
    assert_eq!(built.included.total(), 4);
    assert!(!out.join("index.en.html").exists() && !out.join("regime.json").exists());
    for name in ["draft.en.html", "draft.es.html"] {
        let page = read(&out.join(name));
        assert!(page.contains("NOT FOR PUBLICATION") && page.contains("noindex"));
    }
    let json: serde_json::Value =
        serde_json::from_str(&read(&out.join("regime.draft.json"))).unwrap();
    assert_eq!(json["publishable"], false);
}

#[test]
fn a_build_is_repeatable_escaped_and_loads_nothing_from_outside() {
    let mut f = Fixture::new();
    f.review_all();
    f.write();
    let (a, b) = (f.root.path().join("a"), f.root.path().join("b"));
    build(&f.dir(), &f.tax(), &a, false).unwrap();
    build(&f.dir(), &f.tax(), &b, false).unwrap();
    for name in ["index.en.html", "index.es.html", "regime.json"] {
        assert_eq!(
            read(&a.join(name)),
            read(&b.join(name)),
            "{name} differs between builds"
        );
    }
    let page = read(&a.join("index.en.html"));
    assert!(page.contains("Row A &lt;b&gt;") && !page.contains("Row A <b>"));
    for forbidden in ["<script", " src=", "<link", "@import", "url("] {
        assert!(!page.contains(forbidden), "page contains {forbidden:?}");
    }
    let es = read(&a.join("index.es.html"));
    assert!(es.contains("lang=\"es\"") && es.contains("Coincidencia de materia"));
    assert!(es.contains("no ha sido leído por una persona"));
}

#[test]
fn a_map_that_does_not_validate_writes_nothing() {
    let mut f = Fixture::new();
    f.coverage = f.coverage.replace("harm_types: [h1]", "harm_types: []");
    f.write();
    let out = f.root.path().join("out");
    match build(&f.dir(), &f.tax(), &out, false) {
        Err(BuildError::Issues(issues)) => assert!(!issues.is_empty()),
        other => panic!("expected the build to refuse, got {other:?}"),
    }
    assert!(!out.exists());
}

// ---------------------------------------------------------------- the shipped map

fn repo(path: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(path)
}

#[test]
fn the_shipped_map_validates_and_covers_every_kind_of_incident() {
    let report = validate_path(&repo("regime"), &repo("taxonomy/v0"));
    assert!(report.is_ok(), "{:#?}", report.issues);
    let map = report.map.as_ref().unwrap();
    assert!(
        map.rows.iter().any(|r| r.harm_types.is_empty()),
        "no cross-cutting row"
    );
    for term in [
        "const_art19_n1",
        "law_19628",
        "law_21719",
        "consumer_law_19496",
        "health_authority_rules",
        "neurorights_bill_13828",
    ] {
        assert!(
            map.instruments
                .iter()
                .any(|i| i.regime_term.as_deref() == Some(term)),
            "no instrument for the regime term {term}"
        );
    }
}

#[test]
fn the_shipped_map_has_the_october_2027_switch_on_its_timeline() {
    let report = validate_path(&repo("regime"), &repo("taxonomy/v0"));
    let map = report.map.unwrap();
    let switch = map
        .events
        .iter()
        .find(|e| e.date == "2027-10-15")
        .expect("no 2027-10-15 event");
    for id in ["law_19628", "law_21719"] {
        assert!(
            switch.instruments.iter().any(|i| i == id),
            "the switch does not name {id}"
        );
    }
    assert!(map
        .events
        .iter()
        .any(|e| e.date == "2026-11-23" && e.instruments.iter().any(|i| i == "law_21855")));
}

#[test]
fn nothing_in_the_shipped_map_is_published_until_a_lawyer_has_reviewed_it() {
    // Kamanau's lawyers have not reviewed any row (red line 8). When one does, this test changes
    // with the review record, which is the point: it fails loudly so the change is deliberate.
    let report = validate_path(&repo("regime"), &repo("taxonomy/v0"));
    let map = report.map.unwrap();
    assert!(map.instruments.iter().all(|i| !i.review.is_reviewed()));
    assert!(map.events.iter().all(|e| !e.review.is_reviewed()));
    assert!(map.rows.iter().all(|r| !r.review.is_reviewed()));
}

#[test]
fn the_shipped_bill_is_not_marked_verified_without_a_person_reading_the_chambers_site() {
    let report = validate_path(&repo("regime"), &repo("taxonomy/v0"));
    let map = report.map.unwrap();
    let bill = map
        .instruments
        .iter()
        .find(|i| i.id == "neurorights_bill_13828")
        .unwrap();
    assert!(bill.status_verified_on.is_none() && bill.status_verified_url.is_none());
    assert!(report
        .notes
        .iter()
        .any(|n| n.contains("bill's status has not been verified")));
}

// ---------------------------------------------------------------- the command line

fn nancy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

#[test]
fn the_command_line_validates_and_builds() {
    let out = nancy(&["regime", "validate"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("no problems found"));
    assert!(text(&out).contains("reviewed by a lawyer: 0 of"));

    let dir = tempfile::tempdir().unwrap();
    let to = dir.path().join("regime-out");
    let out = nancy(&["regime", "build", "--out", to.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("Nothing is published yet"));
    assert!(to.join("regime.json").exists() && !to.join("regime.draft.json").exists());

    let out = nancy(&[
        "regime",
        "build",
        "--include-unreviewed",
        "--out",
        to.to_str().unwrap(),
    ]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("DRAFT") && text(&out).contains("Not for publication"));
    assert!(to.join("draft.es.html").exists());
}

#[test]
fn the_command_line_fails_on_a_missing_directory() {
    let out = nancy(&["regime", "validate", "--path", "/definitely/not/here"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(text(&out).contains("regime directory not found"));
}

// ---------------------------------------------------------------- Externado links

#[test]
fn an_externado_link_must_be_in_the_local_list() {
    let mut f = Fixture::new();
    f.instruments = f.instruments.replacen(
        "    status: in_force\n",
        "    status: in_force\n    externado: [CL-99]\n",
        1,
    );
    only_problem(&f, "externado 'CL-99' is not in the local Externado list");
}

#[test]
fn the_shipped_map_links_to_the_externado_database_and_does_not_copy_it() {
    let report = validate_path(&repo("regime"), &repo("taxonomy/v0"));
    let map = report.map.unwrap();
    let linked = |id: &str| {
        map.instruments
            .iter()
            .find(|i| i.id == id)
            .unwrap()
            .externado
            .clone()
    };
    assert_eq!(linked("const_reform_21383"), vec!["CL-02".to_string()]);
    assert_eq!(linked("neurorights_bill_13828"), vec!["CL-01".to_string()]);

    let dir = tempfile::tempdir().unwrap();
    build(&repo("regime"), &repo("taxonomy/v0"), dir.path(), true).unwrap();
    let json = read(&dir.path().join("regime.draft.json"));
    assert!(json.contains("https://www.uexternado.edu.co/wp-content/uploads/2026/11/CL-02."));
}
