// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy lifecycle ...` end to end: the compiled binary, real files, real exit codes.
//! Synthetic data only.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::scratch;

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .args(args)
        .output()
        .unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn all_text(out: &Output) -> String {
    format!("{}{}", stdout(out), stderr(out))
}

struct Rig {
    _dir: tempfile::TempDir,
    ledger: PathBuf,
    stores: Vec<String>,
}

impl Rig {
    fn new() -> Rig {
        let dir = scratch();
        let ledger = dir.path().join("t.ledger.jsonl");
        let kek_dir = dir.path().join("kek");
        fs::create_dir(&kek_dir).unwrap();
        let stores: Vec<String> = [
            "--keystore",
            dir.path().join("keys").to_str().unwrap(),
            "--payloads",
            dir.path().join("payloads").to_str().unwrap(),
            "--kek",
            kek_dir.join("t.kek").to_str().unwrap(),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        assert!(run(&["ledger", "init", ledger.to_str().unwrap()])
            .status
            .success());
        let mut init = vec!["shred", "init"];
        init.extend(stores.iter().map(String::as_str));
        assert!(run(&init).status.success());
        Rig {
            _dir: dir,
            ledger,
            stores,
        }
    }

    fn transition(&self, case: &str, event: &str) -> Output {
        let mut args = vec!["lifecycle", "transition", self.ledger.to_str().unwrap()];
        args.extend(self.stores.iter().map(String::as_str));
        args.extend(["--case-id", case, "--event", event, "--role", "custodian"]);
        run(&args)
    }

    fn ledger_bytes(&self) -> Vec<u8> {
        fs::read(&self.ledger).unwrap()
    }
}

fn new_case_id() -> String {
    stdout(&run(&["ledger", "new-case-id"])).trim().to_string()
}

fn deploy(name: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("deploy/globaleaks")
        .join(name)
        .to_str()
        .unwrap()
        .to_string()
}

#[test]
fn a_legal_step_succeeds_and_prints_the_move() {
    let rig = Rig::new();
    let case = new_case_id();
    let first = rig.transition(&case, "reported");
    assert!(first.status.success(), "{}", all_text(&first));
    assert!(
        stdout(&first).contains("begun, now reported"),
        "{}",
        stdout(&first)
    );
    assert!(stdout(&first).contains("record id:"));

    let second = rig.transition(&case, "triaged");
    assert!(second.status.success());
    assert!(
        stdout(&second).contains("reported -> triaged"),
        "{}",
        stdout(&second)
    );
    assert!(run(&["ledger", "verify", rig.ledger.to_str().unwrap()])
        .status
        .success());
}

#[test]
fn an_illegal_step_exits_1_names_the_rule_and_leaves_the_ledger_alone() {
    let rig = Rig::new();
    let case = new_case_id();
    assert!(rig.transition(&case, "reported").status.success());
    let before = rig.ledger_bytes();

    let out = rig.transition(&case, "order_issued");
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(text.contains("cannot move to `order_issued`"), "{text}");
    assert!(
        text.contains("triaged, closed"),
        "it should say what is allowed: {text}"
    );
    assert!(text.contains("nothing was stored or appended"), "{text}");
    assert_eq!(rig.ledger_bytes(), before);

    // A case with no history can only begin with `reported`.
    let fresh = rig.transition(&new_case_id(), "triaged");
    assert_eq!(fresh.status.code(), Some(1));
    assert!(
        stderr(&fresh).contains("can only begin with `reported`"),
        "{}",
        stderr(&fresh)
    );
    assert_eq!(rig.ledger_bytes(), before);
}

#[test]
fn the_genesis_event_and_record_shredded_are_not_steps() {
    let rig = Rig::new();
    let case = new_case_id();
    assert!(rig.transition(&case, "reported").status.success());
    let before = rig.ledger_bytes();
    let out = rig.transition(&case, "record_shredded");
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("not a step"), "{}", stderr(&out));
    assert_eq!(rig.ledger_bytes(), before);
}

#[test]
fn status_lists_cases_and_counts_and_exits_1_on_an_illegal_entry() {
    let rig = Rig::new();
    let (a, b) = (new_case_id(), new_case_id());
    for (case, event) in [(&a, "reported"), (&b, "reported"), (&b, "triaged")] {
        assert!(rig.transition(case, event).status.success());
    }
    let ok = run(&["lifecycle", "status", rig.ledger.to_str().unwrap()]);
    assert!(ok.status.success(), "{}", all_text(&ok));
    let text = stdout(&ok);
    assert!(text.contains(&a) && text.contains(&b), "{text}");
    assert!(
        text.lines()
            .any(|l| l.starts_with("triaged") && l.trim_end().ends_with('1')),
        "{text}"
    );
    assert!(
        text.lines()
            .any(|l| l.starts_with("reported") && l.trim_end().ends_with('1')),
        "{text}"
    );

    // The low-level tool can write what the state machine would refuse.
    let low = run(&[
        "ledger",
        "append",
        rig.ledger.to_str().unwrap(),
        "--case-id",
        &a,
        "--event",
        "attestation_received",
        "--role",
        "custodian",
        "--commitment",
        &"0".repeat(64),
    ]);
    assert!(low.status.success());
    let bad = run(&["lifecycle", "status", rig.ledger.to_str().unwrap()]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(stderr(&bad).contains("seq 4:"), "{}", stderr(&bad));
    assert!(
        stderr(&bad).contains("nancy lifecycle transition"),
        "{}",
        stderr(&bad)
    );
}

#[test]
fn status_refuses_a_ledger_that_does_not_verify() {
    let rig = Rig::new();
    assert!(rig.transition(&new_case_id(), "reported").status.success());
    let text = fs::read_to_string(&rig.ledger).unwrap();
    fs::write(&rig.ledger, text.replacen("reported", "triaged", 1)).unwrap();
    let out = run(&["lifecycle", "status", rig.ledger.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        !stdout(&out).contains("reported"),
        "must not print states of a ledger that fails"
    );
}

#[test]
fn the_shipped_configuration_passes_check_config() {
    let out = run(&["lifecycle", "check-config", &deploy("statuses.json")]);
    assert!(out.status.success(), "{}", all_text(&out));
    assert!(stdout(&out).contains("5 statuses"), "{}", stdout(&out));
}

#[test]
fn check_config_names_what_is_missing() {
    let dir = scratch();
    let path = dir.path().join("partial.json");
    fs::write(
        &path,
        r#"{"format": "nancy-globaleaks-statuses", "format_version": 1,
            "statuses": [{"id": "closed", "label": {"en": "Closed"}, "order": 1}]}"#,
    )
    .unwrap();
    let out = run(&["lifecycle", "check-config", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(text.contains("no status labelled \"Reported\""), "{text}");
    assert!(
        text.contains("no sub-status \"Nancy: tracking complete\""),
        "{text}"
    );

    // An export is not a configuration.
    let wrong = run(&[
        "lifecycle",
        "check-config",
        &deploy("synthetic-status-export.json"),
    ]);
    assert_eq!(wrong.status.code(), Some(1));
    assert!(
        stderr(&wrong).contains("nancy-globaleaks-statuses"),
        "{}",
        stderr(&wrong)
    );
}

#[test]
fn drift_exits_0_when_the_counts_agree_and_1_when_they_do_not() {
    let rig = Rig::new();
    // One case in each of reported, triaged, request_sent, closed: what the synthetic export says.
    let cases: Vec<String> = (0..4).map(|_| new_case_id()).collect();
    for case in &cases {
        assert!(rig.transition(case, "reported").status.success());
    }
    for case in &cases[1..] {
        assert!(rig.transition(case, "triaged").status.success());
    }
    for case in &cases[2..] {
        assert!(rig.transition(case, "legal_route_chosen").status.success());
        assert!(rig.transition(case, "request_sent").status.success());
    }
    assert!(rig.transition(&cases[3], "closed").status.success());

    let export = deploy("synthetic-status-export.json");
    let agree = run(&[
        "lifecycle",
        "drift",
        rig.ledger.to_str().unwrap(),
        "--export",
        &export,
    ]);
    assert!(agree.status.success(), "{}", all_text(&agree));
    assert!(
        stdout(&agree).contains("Result: no drift"),
        "{}",
        stdout(&agree)
    );

    // One more case in the ledger that the intake tool does not show.
    assert!(rig.transition(&new_case_id(), "reported").status.success());
    let drift = run(&[
        "lifecycle",
        "drift",
        rig.ledger.to_str().unwrap(),
        "--export",
        &export,
    ]);
    assert_eq!(drift.status.code(), Some(1));
    let text = stdout(&drift);
    assert!(text.contains("DRIFT: the ledger has 1 more"), "{text}");
    assert!(text.contains("Counts only"), "{text}");
}

#[test]
fn drift_refuses_an_export_with_a_field_that_could_identify_a_report() {
    let rig = Rig::new();
    let dir = scratch();
    let secret = "SECRET-RECEIPT-0123456789";
    let text = fs::read_to_string(deploy("synthetic-status-export.json")).unwrap();
    let with_receipt = text.replacen(
        r#""reports": 1 }"#,
        &format!(r#""reports": 1, "receipt": "{secret}" }}"#),
        1,
    );
    assert_ne!(text, with_receipt, "the test file did not change");
    let path = dir.path().join("export.json");
    fs::write(&path, with_receipt).unwrap();

    let out = run(&[
        "lifecycle",
        "drift",
        rig.ledger.to_str().unwrap(),
        "--export",
        path.to_str().unwrap(),
    ]);
    assert_eq!(out.status.code(), Some(1));
    let all = all_text(&out);
    assert!(all.contains("no place for report ids"), "{all}");
    assert!(
        !all.contains(secret),
        "the value must never be echoed: {all}"
    );
}

#[test]
fn drift_refuses_a_ledger_that_does_not_verify_and_a_missing_export() {
    let rig = Rig::new();
    let missing = run(&[
        "lifecycle",
        "drift",
        rig.ledger.to_str().unwrap(),
        "--export",
        "/nonexistent/export.json",
    ]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(
        stderr(&missing).contains("cannot open the status file"),
        "{}",
        stderr(&missing)
    );

    fs::write(&rig.ledger, "not a ledger\n").unwrap();
    let broken = run(&[
        "lifecycle",
        "drift",
        rig.ledger.to_str().unwrap(),
        "--export",
        &deploy("synthetic-status-export.json"),
    ]);
    assert_eq!(broken.status.code(), Some(1));
}

#[test]
fn help_lists_the_four_subcommands() {
    let out = run(&["lifecycle", "--help"]);
    assert!(out.status.success());
    let text = stdout(&out);
    for name in ["transition", "status", "check-config", "drift"] {
        assert!(text.contains(name), "no `{name}` in:\n{text}");
    }
}
