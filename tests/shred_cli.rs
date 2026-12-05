// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy shred ...` end to end: the compiled binary, real files, real exit codes. Synthetic data.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const MARKER: &str = "SYNTHETIC-MARKER-DO-NOT-LEAK";

fn nancy() -> Command {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
}

fn run(args: &[&str]) -> Output {
    nancy().args(args).output().unwrap()
}

fn out(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn err(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

struct Rig {
    dir: tempfile::TempDir,
    case: String,
}

impl Rig {
    /// A ledger and a full set of stores, made with the CLI itself.
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let rig = Rig {
            dir,
            case: out(&run(&["ledger", "new-case-id"])).trim().to_string(),
        };
        assert!(run(&["ledger", "init", rig.ledger().to_str().unwrap()])
            .status
            .success());
        // The KEK is kept in a directory of its own, apart from the stores (red line 15).
        fs::create_dir(rig.kek().parent().unwrap()).unwrap();
        let init = run(&[
            "shred",
            "init",
            "--keystore",
            rig.keystore().to_str().unwrap(),
            "--payloads",
            rig.payloads().to_str().unwrap(),
            "--kek",
            rig.kek().to_str().unwrap(),
        ]);
        assert!(init.status.success(), "{}", err(&init));
        rig
    }

    fn ledger(&self) -> PathBuf {
        self.dir.path().join("t.ledger.jsonl")
    }
    fn keystore(&self) -> PathBuf {
        self.dir.path().join("keystore")
    }
    fn payloads(&self) -> PathBuf {
        self.dir.path().join("payloads")
    }
    fn kek(&self) -> PathBuf {
        self.dir.path().join("kek-custody").join("t.kek")
    }

    /// Run `nancy shred <sub> [ledger] --keystore ... --payloads ... --kek ... <extra>`.
    fn shred(&self, sub: &str, with_ledger: bool, extra: &[&str]) -> Output {
        let ledger = self.ledger();
        let (keystore, payloads, kek) = (self.keystore(), self.payloads(), self.kek());
        let mut args = vec!["shred", sub];
        if with_ledger {
            args.push(ledger.to_str().unwrap());
        }
        args.extend([
            "--keystore",
            keystore.to_str().unwrap(),
            "--payloads",
            payloads.to_str().unwrap(),
            "--kek",
            kek.to_str().unwrap(),
        ]);
        args.extend_from_slice(extra);
        run(&args)
    }

    fn add(&self, payload: &str) -> Output {
        let file = self.dir.path().join("payload.json");
        fs::write(&file, payload).unwrap();
        self.shred(
            "add",
            true,
            &[
                "--case-id",
                &self.case,
                "--event",
                "promoted",
                "--role",
                "custodian",
                "--payload-file",
                file.to_str().unwrap(),
            ],
        )
    }

    fn record_id_of(&self, add_output: &Output) -> String {
        out(add_output)
            .lines()
            .find_map(|line| line.strip_prefix("record id: "))
            .expect("add prints a record id")
            .to_string()
    }

    fn verify(&self) -> Output {
        run(&["ledger", "verify", self.ledger().to_str().unwrap()])
    }
}

#[test]
fn init_creates_private_stores_and_never_overwrites() {
    let rig = Rig::new();
    assert_eq!(fs::metadata(rig.kek()).unwrap().len(), 32);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&rig.kek()), 0o600);
        assert_eq!(mode(&rig.keystore()), 0o700);
        assert_eq!(mode(&rig.payloads()), 0o700);
    }
    let kek_before = fs::read(rig.kek()).unwrap();
    let again = rig.shred("init", false, &[]);
    assert_eq!(again.status.code(), Some(1));
    assert!(err(&again).contains("already exists"));
    assert_eq!(fs::read(rig.kek()).unwrap(), kek_before);
}

#[test]
fn add_check_shred_check_and_verify() {
    let rig = Rig::new();
    let added = rig.add(&format!(r#"{{"note":"{MARKER}","n":1}}"#));
    assert!(added.status.success(), "{}", err(&added));
    let record = rig.record_id_of(&added);

    let check = rig.shred("check", true, &["--record-id", &record]);
    assert!(check.status.success(), "{}", err(&check));
    assert!(out(&check).contains("commitment matches"));
    assert!(!out(&check).contains(MARKER), "check printed the content");

    let shredded = rig.shred("record", true, &["--record-id", &record]);
    assert!(shredded.status.success(), "{}", err(&shredded));
    assert!(out(&shredded).contains("shredded"));
    assert!(out(&shredded).contains("not legal deletion"));

    assert!(
        rig.verify().status.success(),
        "the ledger must verify after shredding"
    );

    let after = rig.shred("check", true, &["--record-id", &record]);
    assert_eq!(after.status.code(), Some(1));
    assert!(err(&after).contains("was shredded"), "{}", err(&after));
}

#[test]
fn shredding_twice_says_nothing_changed() {
    let rig = Rig::new();
    let record = rig.record_id_of(&rig.add(r#"{"n":1}"#));
    assert!(rig
        .shred("record", true, &["--record-id", &record])
        .status
        .success());
    let ledger_before = fs::read(rig.ledger()).unwrap();
    let again = rig.shred("record", true, &["--record-id", &record]);
    assert!(again.status.success());
    assert!(out(&again).contains("already shredded"), "{}", out(&again));
    assert!(out(&again).contains("nothing changed"));
    assert_eq!(fs::read(rig.ledger()).unwrap(), ledger_before);
}

#[test]
fn a_payload_can_come_from_standard_input_and_is_never_in_the_ledger() {
    let rig = Rig::new();
    let (keystore, payloads, kek) = (rig.keystore(), rig.payloads(), rig.kek());
    let ledger = rig.ledger();
    let mut child = nancy()
        .args([
            "shred",
            "add",
            ledger.to_str().unwrap(),
            "--keystore",
            keystore.to_str().unwrap(),
            "--payloads",
            payloads.to_str().unwrap(),
            "--kek",
            kek.to_str().unwrap(),
            "--case-id",
            &rig.case,
            "--event",
            "order_issued",
            "--role",
            "lawyer",
            "--payload-file",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(format!(r#"{{"note":"{MARKER}"}}"#).as_bytes())
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", err(&output));
    assert!(!fs::read_to_string(rig.ledger()).unwrap().contains(MARKER));
    assert!(!out(&output).contains(MARKER));
}

#[test]
fn bad_json_is_reported_by_position_never_by_content() {
    let rig = Rig::new();
    let before = fs::read(rig.ledger()).unwrap();
    let bad = rig.add(&format!(r#"{{"note": "{MARKER}", oops}}"#));
    assert_eq!(bad.status.code(), Some(1));
    assert!(err(&bad).contains("not valid JSON"));
    assert!(err(&bad).contains("line 1"));
    assert!(!err(&bad).contains(MARKER));
    assert_eq!(fs::read(rig.ledger()).unwrap(), before);
}

#[test]
fn a_float_payload_is_refused_and_writes_nothing() {
    let rig = Rig::new();
    let before = fs::read(rig.ledger()).unwrap();
    let refused = rig.add(r#"{"score": 0.5}"#);
    assert_eq!(refused.status.code(), Some(1));
    assert_eq!(fs::read(rig.ledger()).unwrap(), before);
    assert_eq!(fs::read_dir(rig.payloads()).unwrap().count(), 1); // just the marker file
}

#[test]
fn the_wrong_kek_is_refused_before_anything_is_touched() {
    let rig = Rig::new();
    let record = rig.record_id_of(&rig.add(r#"{"n":1}"#));
    let other_kek = rig.dir.path().join("other.kek");
    fs::write(&other_kek, [9u8; 32]).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&other_kek, fs::Permissions::from_mode(0o600)).unwrap();
    }
    let (keystore, payloads) = (rig.keystore(), rig.payloads());
    let ledger = rig.ledger();
    let wrong = run(&[
        "shred",
        "record",
        ledger.to_str().unwrap(),
        "--keystore",
        keystore.to_str().unwrap(),
        "--payloads",
        payloads.to_str().unwrap(),
        "--kek",
        other_kek.to_str().unwrap(),
        "--record-id",
        &record,
    ]);
    assert_eq!(wrong.status.code(), Some(1));
    assert!(err(&wrong).contains("wrong KEK"), "{}", err(&wrong));
    // Still readable with the right KEK: the failed attempt destroyed nothing.
    assert!(rig
        .shred("check", true, &["--record-id", &record])
        .status
        .success());
}

#[cfg(unix)]
#[test]
fn a_kek_that_others_can_read_is_refused() {
    use std::os::unix::fs::PermissionsExt;
    let rig = Rig::new();
    fs::set_permissions(rig.kek(), fs::Permissions::from_mode(0o644)).unwrap();
    let refused = rig.add(r#"{"n":1}"#);
    assert_eq!(refused.status.code(), Some(1));
    assert!(err(&refused).contains("chmod 600"), "{}", err(&refused));
}

#[test]
fn replay_destroys_what_a_restored_backup_brought_back() {
    let rig = Rig::new();
    let record = rig.record_id_of(&rig.add(r#"{"n":1}"#));
    let backup = rig.dir.path().join("keystore-backup");
    fs::create_dir(&backup).unwrap();
    for entry in fs::read_dir(rig.keystore()).unwrap() {
        let entry = entry.unwrap();
        fs::copy(entry.path(), backup.join(entry.file_name())).unwrap();
    }
    assert!(rig
        .shred("record", true, &["--record-id", &record])
        .status
        .success());
    for entry in fs::read_dir(&backup).unwrap() {
        let entry = entry.unwrap();
        let target = rig.keystore().join(entry.file_name());
        let _ = fs::remove_file(&target);
        fs::copy(entry.path(), &target).unwrap();
    }
    let replay = rig.shred("replay", true, &[]);
    assert!(replay.status.success(), "{}", err(&replay));
    assert!(out(&replay).contains("1 keys"), "{}", out(&replay));
    let again = rig.shred("replay", true, &[]);
    assert!(out(&again).contains("0 keys"), "{}", out(&again));
}

#[test]
fn a_bad_record_id_is_refused_with_an_example() {
    let rig = Rig::new();
    let bad = rig.shred("check", true, &["--record-id", "3"]);
    assert_eq!(bad.status.code(), Some(2));
    assert!(err(&bad).contains("a record id is"));
}

#[test]
fn shredding_an_unknown_record_changes_nothing() {
    let rig = Rig::new();
    rig.add(r#"{"n":1}"#);
    let before = fs::read(rig.ledger()).unwrap();
    let unknown = rig.shred(
        "record",
        true,
        &["--record-id", &format!("{}:99", rig.case)],
    );
    assert_eq!(unknown.status.code(), Some(1));
    assert!(err(&unknown).contains("no entry for record"));
    assert_eq!(fs::read(rig.ledger()).unwrap(), before);
}

#[test]
fn the_demo_passes() {
    let demo = run(&["shred", "demo"]);
    assert!(demo.status.success(), "{}{}", out(&demo), err(&demo));
    let text = out(&demo);
    assert!(text.lines().last().unwrap().starts_with("PASS: "), "{text}");
    assert!(text.contains("not legal deletion"));
}

#[test]
fn init_names_a_missing_directory_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (keystore, payloads) = (dir.path().join("keystore"), dir.path().join("payloads"));
    let kek = dir.path().join("not-there").join("t.kek");
    let refused = run(&[
        "shred",
        "init",
        "--keystore",
        keystore.to_str().unwrap(),
        "--payloads",
        payloads.to_str().unwrap(),
        "--kek",
        kek.to_str().unwrap(),
    ]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(
        err(&refused).contains("does not exist"),
        "{}",
        err(&refused)
    );
    assert!(!keystore.exists() && !payloads.exists());
}

#[test]
fn a_kek_kept_inside_a_store_is_refused() {
    // Red line 15 (Patch 20, review finding R-04): a KEK inside the key store or the payload store
    // travels with every backup of it.
    for inside_keystore in [true, false] {
        let rig = Rig::new();
        let store = if inside_keystore {
            rig.keystore()
        } else {
            rig.payloads()
        };
        let moved = store.join("t.kek");
        fs::rename(rig.kek(), &moved).unwrap();
        let out = run(&[
            "shred",
            "replay",
            rig.ledger().to_str().unwrap(),
            "--keystore",
            rig.keystore().to_str().unwrap(),
            "--payloads",
            rig.payloads().to_str().unwrap(),
            "--kek",
            moved.to_str().unwrap(),
        ]);
        assert_eq!(out.status.code(), Some(1));
        assert!(err(&out).contains("inside"), "{}", err(&out));
    }
}
