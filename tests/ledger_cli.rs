// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy ledger ...` end to end: the compiled binary, real files, real exit codes.

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use common::scratch;

fn nancy() -> Command {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
}

fn run(args: &[&str]) -> Output {
    nancy().args(args).output().unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

fn new_case_id() -> String {
    stdout(&run(&["ledger", "new-case-id"])).trim().to_string()
}

const COMMITMENT: &str = "b3cc0475bb78a5026098858e9889acf666d31062d513d303314eca31d36e72f2";

fn append(path: &Path, event: &str) -> Output {
    run(&[
        "ledger",
        "append",
        path.to_str().unwrap(),
        "--case-id",
        &new_case_id(),
        "--event",
        event,
        "--role",
        "system",
        "--commitment",
        COMMITMENT,
    ])
}

fn made_ledger(entries: &[&str]) -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = scratch();
    let path = dir.path().join("t.ledger.jsonl");
    assert!(run(&["ledger", "init", path.to_str().unwrap()])
        .status
        .success());
    for event in entries {
        assert!(append(&path, event).status.success());
    }
    (dir, path)
}

fn head_hash(path: &Path) -> String {
    let out = run(&["ledger", "head", path.to_str().unwrap()]);
    assert!(out.status.success());
    stdout(&out)
        .lines()
        .find_map(|line| line.strip_prefix("entry_hash: ").map(str::to_string))
        .unwrap()
}

#[test]
fn init_append_verify_head_round_trip() {
    let (_dir, path) = made_ledger(&["reported", "triaged", "promoted"]);
    let p = path.to_str().unwrap();

    let verify = run(&["ledger", "verify", p]);
    assert!(verify.status.success(), "{}", stderr(&verify));
    let text = stdout(&verify);
    assert!(text.contains("4 entries, no problems found"), "{text}");
    assert!(text.contains("head: seq 3 entry_hash "), "{text}");
    assert!(
        text.contains("cannot see entries removed from the end"),
        "{text}"
    );

    let head = run(&["ledger", "head", p]);
    assert!(head.status.success());
    let text = stdout(&head);
    assert!(text.starts_with("seq: 3\nentry_hash: "), "{text}");
    assert_eq!(head_hash(&path).len(), 64);
}

#[test]
fn verify_fails_with_exit_1_and_names_the_entry_when_a_byte_changes() {
    let (_dir, path) = made_ledger(&["reported", "triaged", "promoted"]);
    let mut raw = fs::read(&path).unwrap();
    let text = String::from_utf8(raw.clone()).unwrap();
    let at = text.find("\"triaged\"").unwrap() + 2;
    raw[at] = b'X';
    fs::write(&path, raw).unwrap();

    let out = run(&["ledger", "verify", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    let err = stderr(&out);
    assert!(err.contains("seq 2:"), "{err}");
    assert!(err.contains("does not verify"), "{err}");
}

#[test]
fn verify_catches_a_deleted_entry() {
    let (_dir, path) = made_ledger(&["reported", "triaged", "promoted"]);
    let text = fs::read_to_string(&path).unwrap();
    let kept: Vec<&str> = text
        .lines()
        .enumerate()
        .filter(|(i, _)| *i != 2)
        .map(|(_, l)| l)
        .collect();
    fs::write(&path, format!("{}\n", kept.join("\n"))).unwrap();
    let out = run(&["ledger", "verify", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("seq 2:"), "{}", stderr(&out));
}

#[test]
fn verify_passes_a_truncated_ledger_but_head_no_longer_matches_the_anchor() {
    let (_dir, path) = made_ledger(&["reported", "triaged", "promoted"]);
    let anchored = head_hash(&path);
    let text = fs::read_to_string(&path).unwrap();
    let first_two: Vec<&str> = text.lines().take(2).collect();
    fs::write(&path, format!("{}\n", first_two.join("\n"))).unwrap();

    let out = run(&["ledger", "verify", path.to_str().unwrap()]);
    assert!(out.status.success(), "documented limit: truncation passes");
    assert_ne!(head_hash(&path), anchored);
}

#[test]
fn init_refuses_to_overwrite() {
    let (_dir, path) = made_ledger(&["reported"]);
    let before = fs::read(&path).unwrap();
    let out = run(&["ledger", "init", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("cannot create the ledger"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn append_refuses_a_ledger_that_does_not_verify_and_writes_nothing() {
    let (_dir, path) = made_ledger(&["reported", "triaged"]);
    let mut raw = fs::read(&path).unwrap();
    let at = raw.len() - 30;
    raw[at] ^= 0x01;
    fs::write(&path, &raw).unwrap();

    let out = append(&path, "promoted");
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("refusing to append"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read(&path).unwrap(), raw);
}

#[test]
fn head_refuses_a_ledger_that_does_not_verify() {
    let (_dir, path) = made_ledger(&["reported"]);
    let mut raw = fs::read(&path).unwrap();
    let at = raw.len() - 30;
    raw[at] ^= 0x01;
    fs::write(&path, raw).unwrap();
    let out = run(&["ledger", "head", path.to_str().unwrap()]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stdout(&out).is_empty(),
        "nothing to publish from a broken ledger"
    );
}

#[test]
fn a_missing_file_is_a_clear_error() {
    let dir = scratch();
    let missing = dir.path().join("nope.jsonl");
    for command in ["verify", "head"] {
        let out = run(&["ledger", command, missing.to_str().unwrap()]);
        assert_eq!(out.status.code(), Some(1), "{command}");
        assert!(
            stderr(&out).contains("cannot open the ledger"),
            "{}",
            stderr(&out)
        );
    }
}

#[test]
fn new_case_id_prints_a_random_uuid_v4() {
    let a = new_case_id();
    let b = new_case_id();
    assert_ne!(a, b);
    for id in [&a, &b] {
        assert_eq!(id.len(), 36);
        assert_eq!(&id[14..15], "4", "{id}");
        assert!(id
            .chars()
            .all(|c| c == '-' || c.is_ascii_hexdigit() && !c.is_ascii_uppercase()));
    }
}

#[test]
fn bad_arguments_are_refused_with_a_useful_message() {
    let dir = scratch();
    let path = dir.path().join("t.ledger.jsonl");
    let p = path.to_str().unwrap();
    assert!(run(&["ledger", "init", p]).status.success());
    let id = new_case_id();

    let cases: [(&[&str], &str); 6] = [
        (
            &[
                "--case-id",
                "receipt-1234",
                "--event",
                "reported",
                "--role",
                "system",
            ],
            "UUID version 4",
        ),
        (
            &[
                "--case-id",
                &id,
                "--event",
                "ledger_initialised",
                "--role",
                "system",
            ],
            "expected one of",
        ),
        (
            &["--case-id", &id, "--event", "approved", "--role", "system"],
            "expected one of",
        ),
        (
            &["--case-id", &id, "--event", "reported", "--role", "alice"],
            "roles, not names",
        ),
        (
            &[
                "--case-id",
                &id,
                "--event",
                "reported",
                "--role",
                "system",
                "--commitment",
                "abc",
            ],
            "64 lowercase hex",
        ),
        (
            &[
                "--case-id",
                &id,
                "--event",
                "reported",
                "--role",
                "system",
                "--commitment",
                &COMMITMENT.to_uppercase(),
            ],
            "64 lowercase hex",
        ),
    ];
    for (args, expect) in cases {
        let mut all = vec!["ledger", "append", p];
        all.extend_from_slice(args);
        if !args.contains(&"--commitment") {
            all.extend(["--commitment", COMMITMENT]);
        }
        let out = run(&all);
        assert!(!out.status.success(), "{args:?}");
        assert!(stderr(&out).contains(expect), "{args:?}: {}", stderr(&out));
    }
    // None of the refused appends wrote anything.
    let report = nancy::ledger::verify_bytes(&fs::read(&path).unwrap());
    assert_eq!(report.entries, 1);
}

#[test]
fn ledger_without_a_subcommand_is_an_error() {
    assert!(!run(&["ledger"]).status.success());
}

/// "Concurrent appends from two processes do not corrupt the file."
#[test]
fn concurrent_appends_from_separate_processes_keep_the_chain_intact() {
    const PROCESSES: usize = 6;
    const PER_PROCESS: usize = 8;
    let (_dir, path) = made_ledger(&[]);
    let children: Vec<_> = (0..PROCESSES)
        .map(|_| {
            let script = format!(
                "for i in $(seq {PER_PROCESS}); do \"$NANCY\" ledger append \"$LEDGER\" \
                 --case-id \"$(\"$NANCY\" ledger new-case-id)\" --event triaged --role system \
                 --commitment {COMMITMENT} >/dev/null || exit 1; done"
            );
            Command::new("sh")
                .args(["-c", &script])
                .env("NANCY", env!("CARGO_BIN_EXE_nancy"))
                .env("LEDGER", &path)
                .spawn()
                .unwrap()
        })
        .collect();
    for mut child in children {
        assert!(child.wait().unwrap().success());
    }
    let out = run(&["ledger", "verify", path.to_str().unwrap()]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains(&format!("{} entries", 1 + PROCESSES * PER_PROCESS)));
}

// ---- the independent verifier and the demo ----------------------------------------------------

fn have(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

#[test]
fn the_python_oracle_agrees_on_a_ledger_nancy_built() {
    if !have("python3") {
        eprintln!("skipped: python3 is not installed");
        return;
    }
    let (_dir, path) = made_ledger(&["reported", "triaged", "promoted", "request_sent"]);
    let py = Command::new("python3")
        .args(["scripts/verify_ledger.py", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert!(py.status.success(), "{}", stdout(&py));
    assert!(
        stdout(&py).contains(&head_hash(&path)),
        "both verifiers must report the same head"
    );

    let mut raw = fs::read(&path).unwrap();
    let at = raw.len() / 2;
    raw[at] ^= 0x01;
    fs::write(&path, raw).unwrap();
    let py = Command::new("python3")
        .args(["scripts/verify_ledger.py", path.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(py.status.code(), Some(1));
}

#[test]
fn the_python_oracle_passes_the_shared_vectors() {
    if !have("python3") {
        eprintln!("skipped: python3 is not installed");
        return;
    }
    let out = Command::new("python3")
        .args([
            "scripts/verify_ledger.py",
            "--vectors",
            "tests/vectors/ledger-v1.json",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stdout(&out));
}

#[test]
fn the_demo_script_passes() {
    if !have("bash") {
        eprintln!("skipped: bash is not installed");
        return;
    }
    let out = Command::new("bash")
        .arg("examples/ledger_demo.sh")
        .env("NANCY", env!("CARGO_BIN_EXE_nancy"))
        .output()
        .unwrap();
    let text = stdout(&out);
    assert!(out.status.success(), "{text}\n{}", stderr(&out));
    assert!(text.lines().last().unwrap().starts_with("PASS: "), "{text}");
}
