// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy promote ...` end to end: the compiled binary, real files, real exit codes. Synthetic
//! data only. Forms go in on standard input, as they should in use.

mod common;

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use common::scratch;
use serde_json::{json, Value};

fn run_with(args: &[&str], stdin: Option<&str>) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_nancy"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        let mut pipe = child.stdin.take().unwrap();
        if let Some(text) = stdin {
            // A reader that stops early (a refused form) closes the pipe; that is not an error.
            let _ = pipe.write_all(text.as_bytes());
        }
    }
    child.wait_with_output().unwrap()
}

fn run(args: &[&str]) -> Output {
    run_with(args, None)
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

fn taxonomy_dir() -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("taxonomy/v0")
        .to_str()
        .unwrap()
        .to_string()
}

struct Rig {
    dir: tempfile::TempDir,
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
            dir,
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

    fn triaged(&self) -> String {
        let case = stdout(&run(&["ledger", "new-case-id"])).trim().to_string();
        assert!(self.transition(&case, "reported").status.success());
        assert!(self.transition(&case, "triaged").status.success());
        case
    }

    fn gate(&self, command: &str, case: &str, role: &str, form: &Value) -> Output {
        self.gate_text(command, case, role, &form.to_string())
    }

    fn gate_text(&self, command: &str, case: &str, role: &str, form: &str) -> Output {
        let tax = taxonomy_dir();
        let mut args = vec!["promote", command, self.ledger.to_str().unwrap()];
        args.extend(self.stores.iter().map(String::as_str));
        args.extend([
            "--taxonomy",
            &tax,
            "--case-id",
            case,
            "--role",
            role,
            "--form",
            "-",
        ]);
        run_with(&args, Some(form))
    }

    fn audit(&self) -> Output {
        let tax = taxonomy_dir();
        let mut args = vec!["promote", "audit", self.ledger.to_str().unwrap()];
        args.extend(self.stores.iter().map(String::as_str));
        args.extend(["--taxonomy", &tax]);
        run(&args)
    }

    /// Every file under the scratch directory, by name and content.
    fn snapshot(&self) -> Vec<(String, Vec<u8>)> {
        fn walk(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
            for item in fs::read_dir(dir).unwrap() {
                let path = item.unwrap().path();
                if path.is_dir() {
                    walk(root, &path, out);
                } else {
                    let name = path
                        .strip_prefix(root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned();
                    out.push((name, fs::read(&path).unwrap()));
                }
            }
        }
        let mut files = Vec::new();
        walk(self.dir.path(), self.dir.path(), &mut files);
        files.sort();
        files
    }
}

fn form(decision: Option<Value>) -> Value {
    let mut form = json!({
        "occurred_period": "2026-03",
        "affected_group": ["adult_consumer"],
        "consent_quality": ["bundled_in_terms"],
        "context": ["consumer_recreational"],
        "data_layer": ["derived_metric"],
        "harm_status": ["realized"],
        "harm_type": ["surveillance"],
        "permanence": ["functional"],
        "regime": ["law_19628"],
        "remedy_status": ["none_sought"],
        "right_affected": ["mental_privacy"],
        "checklist": {"public_matter": "no", "small_employer": "no", "unique_public_timing": "no"}
    });
    if let Some(decision) = decision {
        form["decision"] = decision;
    }
    form
}

fn override_rare() -> Value {
    json!({"overrides": ["rare_combination"], "second_approval": {"role": "custodian"}})
}

/// Values that only the record holds. None may appear in any output or on any disk.
const RECORD_VALUES: [&str; 4] = [
    "surveillance",
    "mental_privacy",
    "bundled_in_terms",
    "law_19628",
];

#[test]
fn the_template_is_blank_json_and_the_allowed_values_go_to_standard_error() {
    let out = run(&["promote", "template", "--taxonomy", &taxonomy_dir()]);
    assert!(out.status.success());
    let template: Value = serde_json::from_str(&stdout(&out)).expect("standard output is JSON");
    assert!(template["occurred_period"].is_null());
    assert!(template["checklist"]["public_matter"].is_null());
    assert_eq!(template["harm_type"], json!([]));
    let help = stderr(&out);
    assert!(help.contains("harm_type:") && help.contains("surveillance"));
    assert!(help.contains("There is no field for text"));

    // Handing the blank template straight back is refused.
    let rig = Rig::new();
    let case = rig.triaged();
    let out = rig.gate("check", &case, "recipient", &template);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("the form is not valid"));
}

#[test]
fn a_blocked_record_is_refused_and_a_refusal_writes_nothing() {
    let rig = Rig::new();
    let case = rig.triaged();
    let before = rig.snapshot();

    let out = rig.gate("check", &case, "recipient", &form(None));
    assert_eq!(out.status.code(), Some(1));
    let text = stdout(&out);
    assert!(text.contains("BLOCKED") && text.contains("rare_combination"));
    assert!(text.contains("would refuse"));
    assert!(
        text.contains("nothing is publishable at first"),
        "SC-3 asks for this in every output"
    );
    assert_eq!(rig.snapshot(), before, "a dry run wrote something");

    let out = rig.gate("add", &case, "recipient", &form(None));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("nothing was stored or appended"));
    assert_eq!(rig.snapshot(), before, "a refusal wrote something");
    for value in RECORD_VALUES {
        assert!(
            !all_text(&out).contains(value),
            "output repeated a record value"
        );
    }
}

#[test]
fn an_override_with_a_second_approver_promotes_and_everything_stays_encrypted() {
    let rig = Rig::new();
    let case = rig.triaged();
    let ok = form(Some(override_rare()));

    let dry = rig.gate("check", &case, "recipient", &ok);
    assert!(dry.status.success(), "{}", all_text(&dry));
    assert!(stdout(&dry).contains("would accept"));

    let out = rig.gate("add", &case, "recipient", &ok);
    assert!(out.status.success(), "{}", all_text(&out));
    let text = stdout(&out);
    assert!(text.contains("triaged -> promoted"));
    assert!(text.contains("appended seq 3 (promoted)"));
    assert!(text.contains(&format!("record id: {case}:3")));
    assert!(text.contains("Roles are labels"));

    // The ledger holds a `promoted` entry by the recipient and still verifies.
    let ledger = fs::read_to_string(&rig.ledger).unwrap();
    assert!(ledger
        .lines()
        .last()
        .unwrap()
        .contains("\"event_type\":\"promoted\""));
    assert!(ledger
        .lines()
        .last()
        .unwrap()
        .contains("\"actor_role\":\"recipient\""));
    assert!(run(&["ledger", "verify", rig.ledger.to_str().unwrap()])
        .status
        .success());

    // No record value is readable anywhere: ledger, key store, payload store, KEK, or output.
    for (name, bytes) in rig.snapshot() {
        let content = String::from_utf8_lossy(&bytes);
        for value in RECORD_VALUES {
            assert!(!content.contains(value), "{value} is readable in {name}");
        }
    }
    for value in RECORD_VALUES {
        assert!(!all_text(&out).contains(value) && !all_text(&dry).contains(value));
    }
    // The case moves on afterwards, and a second promotion is refused.
    let again = rig.gate("add", &case, "recipient", &ok);
    assert_eq!(again.status.code(), Some(1));
    assert!(stderr(&again).contains("cannot move to `promoted`"));
    assert!(rig.transition(&case, "legal_route_chosen").status.success());
}

#[test]
fn roles_are_checked_and_the_threshold_is_not_an_option() {
    let rig = Rig::new();
    let case = rig.triaged();
    let before = rig.snapshot();
    let out = rig.gate("add", &case, "system", &form(Some(override_rare())));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("`system` cannot promote"));

    let same = json!({"overrides": ["rare_combination"], "second_approval": {"role": "recipient"}});
    let out = rig.gate("add", &case, "recipient", &form(Some(same)));
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("same role"));
    assert_eq!(rig.snapshot(), before);

    let out = rig.gate("add", &case, "tourist", &form(Some(override_rare())));
    assert_eq!(
        out.status.code(),
        Some(2),
        "an unknown role is a usage error"
    );

    // There is no way to lower k from the command line.
    let tax = taxonomy_dir();
    let mut args = vec!["promote", "add", rig.ledger.to_str().unwrap()];
    args.extend(rig.stores.iter().map(String::as_str));
    args.extend([
        "--taxonomy",
        &tax,
        "--case-id",
        &case,
        "--form",
        "-",
        "--k",
        "1",
    ]);
    let out = run_with(&args, Some("{}"));
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(rig.snapshot(), before);
}

#[test]
fn a_plain_lifecycle_transition_is_refused_with_a_pointer_to_the_gate() {
    let rig = Rig::new();
    let case = rig.triaged();
    let before = rig.snapshot();
    let out = rig.transition(&case, "promoted");
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(
        text.contains("promotion gate") && text.contains("nancy promote add"),
        "{text}"
    );
    assert!(text.contains("nothing was stored or appended"));
    assert_eq!(rig.snapshot(), before);
}

#[test]
fn bad_input_is_reported_by_position_and_rule_and_never_echoed() {
    const MARKER: &str = "ZQXJ-TYPED-TEXT-4471";
    let rig = Rig::new();
    let case = rig.triaged();
    let before = rig.snapshot();

    // Not JSON: line and column only.
    let out = rig.gate_text(
        "add",
        &case,
        "recipient",
        &format!("{{ \"notes\": {MARKER} }}"),
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("not valid JSON (line 1, column"));
    assert!(!all_text(&out).contains(MARKER));

    // Valid JSON with typed text in a key, a value and a period.
    let mut bad = form(None);
    bad[MARKER] = json!(MARKER);
    bad["harm_type"] = json!([MARKER]);
    bad["occurred_period"] = json!(MARKER);
    let out = rig.gate("add", &case, "recipient", &bad);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("the form is not valid"));
    assert!(!all_text(&out).contains(MARKER), "typed text was echoed");

    // Far too large to be a form.
    let big = format!("{{\"x\": \"{}\"}}", "a".repeat(70 * 1024));
    let out = rig.gate_text("check", &case, "recipient", &big);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("larger than"));

    // A missing form file is a plain error.
    let tax = taxonomy_dir();
    let mut args = vec!["promote", "check", rig.ledger.to_str().unwrap()];
    args.extend(rig.stores.iter().map(String::as_str));
    args.extend([
        "--taxonomy",
        &tax,
        "--case-id",
        &case,
        "--form",
        "/nonexistent/form.json",
    ]);
    assert_eq!(run(&args).status.code(), Some(1));
    assert_eq!(rig.snapshot(), before);
}

#[test]
fn the_audit_passes_honest_promotions_and_fails_one_written_around_the_gate() {
    let rig = Rig::new();
    let honest = rig.triaged();
    assert!(rig
        .gate("add", &honest, "recipient", &form(Some(override_rare())))
        .status
        .success());

    let out = rig.audit();
    assert!(out.status.success(), "{}", all_text(&out));
    let text = stdout(&out);
    assert!(
        text.contains("promoted entries in the ledger: 1; backed by a valid record of the gate: 1")
    );
    assert!(text.contains("second approver: custodian, overrode: rare_combination"));

    // The low-level tools can still write the event; the audit is what finds it.
    let around = rig.triaged();
    let out = run(&[
        "ledger",
        "append",
        rig.ledger.to_str().unwrap(),
        "--case-id",
        &around,
        "--event",
        "promoted",
        "--role",
        "custodian",
        "--commitment",
        &"0".repeat(64),
    ]);
    assert!(out.status.success());
    let out = rig.audit();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("not backed by a readable record"),
        "{}",
        stderr(&out)
    );
    assert!(stdout(&out).contains("with a problem: 1"));
}
