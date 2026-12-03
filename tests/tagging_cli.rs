// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy tagging ...` end to end: the compiled binary, real files, real exit codes (Patch 15).
//!
//! The policy text and the model's answer are invented for this test. Nothing here contacts a model.

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use sha2::{Digest, Sha256};

const POLICY: &str = "We never sell your data. You can ask us to delete your account. We may share data with partners.";

fn nancy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().unwrap()
}

fn path(dir: &Path, name: &str) -> String {
    dir.join(name).to_string_lossy().into_owned()
}

fn sha(text: &str) -> String {
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Workspace {
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Workspace {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("versions/Example")).unwrap();
        fs::write(
            dir.path().join("versions/Example/Privacy Policy.md"),
            POLICY,
        )
        .unwrap();
        Workspace { dir }
    }

    fn p(&self, name: &str) -> String {
        path(self.dir.path(), name)
    }
}

const ANSWER: &str = r#"Here is the JSON:
{"tags": [
  {"tag": "sale_or_sharing", "quote": "We never sell your data."},
  {"tag": "deletion_rights", "quote": "You can ask us to delete your account."},
  {"tag": "model_training", "quote": "We may share data with partners."},
  {"tag": "made_up", "quote": "We never sell your data."}
]}"#;

fn import(ws: &Workspace, answer: &str, model_version: &str) -> Output {
    fs::write(ws.dir.path().join("answer.txt"), answer).unwrap();
    nancy(&[
        "tagging",
        "import",
        "--doc",
        "Example/Privacy Policy",
        "--language",
        "en",
        "--versions",
        &ws.p("versions"),
        "--output",
        &ws.p("answer.txt"),
        "--model",
        "test-model",
        "--model-version",
        model_version,
        "--hosting",
        "local",
        "--run-date",
        "2026-12-03",
        "--proposals",
        &ws.p("proposals"),
    ])
}

fn run_id(import_output: &Output) -> String {
    out(import_output)
        .split_whitespace()
        .nth(1)
        .unwrap()
        .trim_end_matches(':')
        .to_string()
}

fn decide(ws: &Workspace, from: &str, to: &str, decisions: &[&str]) {
    let csv = fs::read_to_string(ws.p(from)).unwrap();
    let mut lines: Vec<String> = csv.lines().map(str::to_string).collect();
    assert_eq!(lines.len(), decisions.len() + 1, "{csv}");
    for (line, decision) in lines.iter_mut().skip(1).zip(decisions) {
        assert!(line.ends_with(",,,"), "{line}");
        line.truncate(line.len() - 3);
        line.push_str(&format!(",{decision}"));
    }
    fs::write(ws.p(to), lines.join("\n") + "\n").unwrap();
}

#[test]
fn definitions_check_says_how_much_of_the_spanish_is_unreviewed() {
    let output = nancy(&["tagging", "check-definitions"]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let text = out(&output);
    assert!(text.contains("8 clause tags"), "{text}");
    assert!(
        text.contains("8 of 8 tags has not been reviewed")
            || text.contains("of 8 tags has not been reviewed"),
        "{text}"
    );
}

#[test]
fn the_prompt_carries_the_text_and_the_definitions_and_sends_nothing() {
    let ws = Workspace::new();
    let output = nancy(&[
        "tagging",
        "prompt",
        "--doc",
        "Example/Privacy Policy",
        "--language",
        "en",
        "--versions",
        &ws.p("versions"),
    ]);
    assert_eq!(code(&output), 0, "{}", err(&output));
    let prompt = out(&output);
    assert!(prompt.contains(&format!(
        "===BEGIN DOCUMENT===\n{POLICY}\n===END DOCUMENT==="
    )));
    assert!(prompt.contains("- model_training (Model training)"));
    assert!(err(&output).contains(&sha(POLICY)));

    let missing = nancy(&[
        "tagging",
        "prompt",
        "--doc",
        "Example/Nope",
        "--language",
        "en",
        "--versions",
        &ws.p("versions"),
    ]);
    assert_eq!(code(&missing), 1);
    let escape = nancy(&[
        "tagging",
        "prompt",
        "--doc",
        "../etc/passwd",
        "--language",
        "en",
        "--versions",
        &ws.p("versions"),
    ]);
    assert_eq!(code(&escape), 1);
}

#[test]
fn from_a_model_answer_to_published_tags_and_back_to_stale() {
    let ws = Workspace::new();

    // Import keeps what is in the text and says what it threw away.
    let imported = import(&ws, ANSWER, "1");
    assert_eq!(code(&imported), 0, "{}", err(&imported));
    assert!(
        out(&imported).contains("3 proposals kept, 1 entries thrown away"),
        "{}",
        out(&imported)
    );
    assert!(out(&imported).contains("`made_up` is not a clause tag"));
    let id = run_id(&imported);
    assert!(Path::new(&ws.p(&format!("proposals/{id}.json"))).exists());

    // The same answer again is the same run: refused, not duplicated.
    let again = import(&ws, ANSWER, "1");
    assert_eq!(code(&again), 1);
    assert!(
        err(&again).contains("does not overwrite"),
        "{}",
        err(&again)
    );

    // Export for review; nothing is published until a person decides.
    let exported = nancy(&[
        "tagging",
        "review-export",
        "--proposals",
        &ws.p("proposals"),
        "--out",
        &ws.p("review.csv"),
    ]);
    assert_eq!(code(&exported), 0, "{}", err(&exported));
    let overwrite = nancy(&[
        "tagging",
        "review-export",
        "--proposals",
        &ws.p("proposals"),
        "--out",
        &ws.p("review.csv"),
    ]);
    assert_eq!(
        code(&overwrite),
        1,
        "a second export would lose the reviewer's work"
    );

    let common = |extra: &[&str]| -> Vec<String> {
        let mut args: Vec<String> = ["tagging"].iter().map(|s| s.to_string()).collect();
        args.extend(extra.iter().map(|s| s.to_string()));
        args.extend(
            [
                "--proposals",
                &ws.p("proposals"),
                "--versions",
                &ws.p("versions"),
            ]
            .iter()
            .map(|s| s.to_string()),
        );
        args
    };
    let run = |extra: &[&str]| {
        let args = common(extra);
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        nancy(&refs)
    };

    let undecided = run(&["status", "--review", &ws.p("review.csv"), "--strict"]);
    assert_eq!(code(&undecided), 1);
    assert!(
        out(&undecided).contains("3 awaiting a decision"),
        "{}",
        out(&undecided)
    );
    let not_yet = run(&[
        "publish",
        "--review",
        &ws.p("review.csv"),
        "--out",
        &ws.p("tags-empty.json"),
    ]);
    assert_eq!(code(&not_yet), 0);
    let empty: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.p("tags-empty.json")).unwrap()).unwrap();
    assert_eq!(
        empty["tags"].as_array().unwrap().len(),
        0,
        "an undecided tag was published"
    );
    assert_eq!(empty["documents"][0]["fully_reviewed"], false);

    // A person decides: accept, correct, reject (rows are in text order).
    decide(
        &ws,
        "review.csv",
        "decided.csv",
        &[
            "accept,,maintainer",
            "accept,,lawyer",
            "correct,sale_or_sharing,maintainer",
        ],
    );
    let ok = run(&["status", "--review", &ws.p("decided.csv"), "--strict"]);
    assert_eq!(code(&ok), 0, "{}{}", out(&ok), err(&ok));
    let published = run(&[
        "publish",
        "--review",
        &ws.p("decided.csv"),
        "--out",
        &ws.p("tags.json"),
    ]);
    assert_eq!(code(&published), 0, "{}", err(&published));
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.p("tags.json")).unwrap()).unwrap();
    assert_eq!(value["tags"].as_array().unwrap().len(), 3);
    assert_eq!(value["tags"][2]["tag"], "sale_or_sharing");
    assert_eq!(value["tags"][2]["proposed_tag"], "model_training");
    assert_eq!(value["tags"][0]["reviewers"][0], "maintainer");
    assert_eq!(value["tags"][0]["sources"][0]["model"], "test-model");
    assert_eq!(value["spanish_definitions_reviewed"], false);
    assert_eq!(
        code(&run(&[
            "publish",
            "--review",
            &ws.p("decided.csv"),
            "--out",
            &ws.p("tags.json")
        ])),
        1
    );

    // An edited quote in the review file is caught.
    let tampered = fs::read_to_string(ws.p("decided.csv")).unwrap().replacen(
        "We never sell your data.",
        "We never sell data.",
        1,
    );
    fs::write(ws.p("tampered.csv"), tampered).unwrap();
    let bad = run(&["status", "--review", &ws.p("tampered.csv")]);
    assert_eq!(code(&bad), 1);
    assert!(err(&bad).contains("not to be edited"), "{}", err(&bad));

    // The policy changes: every tag on the old text is stale and nothing of it is published.
    fs::write(
        ws.dir.path().join("versions/Example/Privacy Policy.md"),
        format!("{POLICY} We now train models on your sessions."),
    )
    .unwrap();
    let stale = run(&["status", "--review", &ws.p("decided.csv"), "--strict"]);
    assert_eq!(code(&stale), 1);
    assert!(out(&stale).contains("STALE"), "{}", out(&stale));
    assert!(
        out(&stale).contains("0 tags would be published"),
        "{}",
        out(&stale)
    );
    let after = run(&[
        "publish",
        "--review",
        &ws.p("decided.csv"),
        "--out",
        &ws.p("tags-after.json"),
    ]);
    assert_eq!(code(&after), 0);
    let value: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(ws.p("tags-after.json")).unwrap()).unwrap();
    assert_eq!(
        value["tags"].as_array().unwrap().len(),
        0,
        "a tag on a changed policy was published"
    );
}

#[test]
fn an_answer_that_is_not_json_is_refused_and_nothing_is_kept() {
    let ws = Workspace::new();
    let output = import(&ws, "I could not find any clauses.", "1");
    assert_eq!(code(&output), 1);
    assert!(err(&output).contains("not JSON"), "{}", err(&output));
    assert!(!Path::new(&ws.p("proposals")).exists());
}

#[test]
fn evaluate_and_agreement_report_numbers_only_from_data() {
    let ws = Workspace::new();
    let hash = sha(POLICY);
    let gold = |tags: &str| {
        format!(
            r#"{{"format":"nancy-clause-gold","format_version":1,"documents":[{{"doc_id":"Example/Privacy Policy","language":"en","text_sha256":"{hash}","tags":[{tags}]}}]}}"#
        )
    };
    fs::write(
        ws.p("gold1.json"),
        gold(r#"{"tag":"sale_or_sharing","quote":"We never sell your data."},{"tag":"deletion_rights","quote":"You can ask us to delete your account."}"#),
    )
    .unwrap();
    fs::write(
        ws.p("gold2.json"),
        gold(r#"{"tag":"sale_or_sharing","quote":"We never sell your data."},{"tag":"model_training","quote":"We may share data with partners."}"#),
    )
    .unwrap();

    let agree = nancy(&[
        "tagging",
        "agreement",
        &ws.p("gold1.json"),
        &ws.p("gold2.json"),
        "--versions",
        &ws.p("versions"),
    ]);
    assert_eq!(code(&agree), 0, "{}", err(&agree));
    let text = out(&agree);
    assert!(
        text.contains("| **all tags** | 2 | 2 | 1 | 50.0% |"),
        "{text}"
    );
    assert!(text.contains("Cohen's kappa: 0.33"), "{text}");

    // With no runs there is nothing to report, and Nancy says so instead of printing zeros.
    let none = nancy(&[
        "tagging",
        "evaluate",
        "--gold",
        &ws.p("gold1.json"),
        "--proposals",
        &ws.p("empty"),
        "--versions",
        &ws.p("versions"),
    ]);
    assert_eq!(
        code(&none),
        1,
        "a missing proposals folder is an error, not an empty report"
    );

    let imported = import(&ws, ANSWER, "1");
    assert_eq!(code(&imported), 0);
    let evaluated = nancy(&[
        "tagging",
        "evaluate",
        "--gold",
        &ws.p("gold1.json"),
        "--proposals",
        &ws.p("proposals"),
        "--versions",
        &ws.p("versions"),
        "--out",
        &ws.p("report.md"),
    ]);
    assert_eq!(code(&evaluated), 0, "{}", err(&evaluated));
    let report = fs::read_to_string(ws.p("report.md")).unwrap();
    assert!(report.contains("test-model 1 (local), English"), "{report}");
    assert!(
        report.contains("| sale_or_sharing | 100.0% | 100.0% | 1 | 0 | 0 |"),
        "{report}"
    );
    assert!(
        report.contains("| model_training | 0.0% | n/a | 0 | 1 | 0 |"),
        "{report}"
    );
    assert!(report.contains("1 of 4"), "{report}");

    // A gold file labelled on another text is refused.
    fs::write(
        ws.dir.path().join("versions/Example/Privacy Policy.md"),
        "Changed.",
    )
    .unwrap();
    let stale = nancy(&[
        "tagging",
        "agreement",
        &ws.p("gold1.json"),
        &ws.p("gold2.json"),
        "--versions",
        &ws.p("versions"),
    ]);
    assert_eq!(code(&stale), 1);
    assert!(err(&stale).contains("labelled on"), "{}", err(&stale));
}
