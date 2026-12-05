// SPDX-License-Identifier: AGPL-3.0-or-later
//! The periodic job example (`examples/anchor_job.sh`, Patch 14), run for real.
//!
//! Nancy sends nothing, so the job does the sending with `curl` and `ots`. Here those two are
//! stand-ins in a folder put first on `PATH`: a `curl` that answers with a time-stamp response
//! (made by a throwaway `openssl` authority, or crafted without a signature) and an `ots` that
//! writes a pending proof and later a finished one. No network is used and none is needed.

mod common;

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{crafted_ots_proof, crafted_tsa_response, scratch, LocalTsa};
use nancy::ledger::{Hex32, Ledger};
use nancy::receipt::statement::Subject;

const COMMITMENT: &str = "b3cc0475bb78a5026098858e9889acf666d31062d513d303314eca31d36e72f2";

fn nancy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .args(args)
        .output()
        .unwrap()
}

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A ledger with genesis and `entries` more entries, so the head is `seq == entries`.
fn make_ledger(dir: &Path, entries: usize) -> PathBuf {
    let path = dir.join("case.ledger.jsonl");
    assert!(nancy(&["ledger", "init", s(&path)]).status.success());
    append(&path, entries);
    path
}

fn append(path: &Path, more: usize) {
    let case = text(&nancy(&["ledger", "new-case-id"]).stdout)
        .trim()
        .to_string();
    for _ in 0..more {
        let out = nancy(&[
            "ledger",
            "append",
            s(path),
            "--case-id",
            &case,
            "--event",
            "triaged",
            "--role",
            "system",
            "--commitment",
            COMMITMENT,
        ]);
        assert!(out.status.success(), "{}", text(&out.stderr));
    }
}

/// The hash the job will ask to have stamped for the ledger's head.
fn head_statement_hash(ledger: &Path) -> Hex32 {
    let entries = Ledger::open(ledger).entries().unwrap();
    let head = entries.last().unwrap();
    Subject {
        seq: head.seq,
        entry_hash: head.entry_hash,
    }
    .statement_hash()
}

fn script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o755)).unwrap();
}

/// A `curl` that records that it was called, and answers by copying `$SHIM_ANSWER` to the `-o`
/// file (a fixed answer) or, if `$TSA_CNF` is set, by running `openssl ts -reply` on the request.
fn install_curl(bin: &Path) {
    script(
        bin,
        "curl",
        r#"echo "$@" >> "$SHIM_LOG"
out=""; req=""
while [ $# -gt 0 ]; do
  case "$1" in
    -o) out="$2"; shift ;;
    --data-binary) req="${2#@}"; shift ;;
  esac
  shift
done
[ "${SHIM_FAIL:-}" = 1 ] && exit 22
if [ -n "${TSA_CNF:-}" ]; then
  exec openssl ts -reply -config "$TSA_CNF" -queryfile "$req" -out "$out"
fi
cp "$SHIM_ANSWER" "$out""#,
    );
}

/// An `ots` whose `stamp` writes FILE.ots from `$OTS_PENDING`, and whose `upgrade` replaces the
/// file with `$OTS_FINISHED` once that variable is set.
fn install_ots(bin: &Path) {
    script(
        bin,
        "ots",
        r#"echo "ots $@" >> "$SHIM_LOG"
case "$1" in
  stamp) cp "$OTS_PENDING" "$2.ots" ;;
  upgrade) if [ -n "${OTS_FINISHED:-}" ]; then cp "$OTS_FINISHED" "$2"; fi ;;
esac"#,
    );
}

struct Job {
    work: tempfile::TempDir,
    ledger: PathBuf,
    bin: PathBuf,
    log: PathBuf,
}

impl Job {
    fn new(entries: usize) -> Job {
        let work = scratch();
        let bin = work.path().join("bin");
        fs::create_dir(&bin).unwrap();
        install_curl(&bin);
        install_ots(&bin);
        let ledger = make_ledger(work.path(), entries);
        let log = work.path().join("shim.log");
        Job {
            work,
            ledger,
            bin,
            log,
        }
    }

    fn anchors(&self) -> PathBuf {
        nancy::receipt::anchor::anchors_dir_for(&self.ledger)
    }

    /// Run the job with the stand-ins first on PATH and `env` added.
    fn run(&self, env: &[(&str, &str)]) -> Output {
        let path = format!(
            "{}:{}",
            self.bin.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        let mut cmd = Command::new("bash");
        cmd.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/anchor_job.sh"))
            .env("PATH", path)
            .env("NANCY", env!("CARGO_BIN_EXE_nancy"))
            .env("LEDGER", &self.ledger)
            .env("SHIM_LOG", &self.log);
        for (key, value) in env {
            cmd.env(key, value);
        }
        cmd.output().unwrap()
    }

    fn calls(&self) -> String {
        fs::read_to_string(&self.log).unwrap_or_default()
    }

    fn files(&self, suffix: &str) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.anchors())
            .map(|dir| {
                dir.map(|item| item.unwrap().file_name().into_string().unwrap())
                    .filter(|name| name.ends_with(suffix))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }
}

fn crafted_answer(job: &Job) -> PathBuf {
    let path = job.work.path().join("answer.tsr");
    fs::write(
        &path,
        crafted_tsa_response(&head_statement_hash(&job.ledger), "20261202020841Z"),
    )
    .unwrap();
    path
}

#[test]
fn the_job_stamps_the_head_and_stores_the_answer() {
    let job = Job::new(3);
    let answer = crafted_answer(&job);
    let out = job.run(&[
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("SHIM_ANSWER", s(&answer)),
    ]);
    let (so, se) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{so}\n{se}");
    assert!(so.contains("stored a time-stamp token for head 3"), "{so}");
    assert_eq!(job.files(".tsr").len(), 1);
    assert_eq!(job.files(".json").len(), 1);
    // The request sent was the request file, to the address given, and nothing else.
    let calls = job.calls();
    assert!(calls.contains("https://authority.invalid/tsr"), "{calls}");
    assert!(calls.contains("application/timestamp-query"), "{calls}");
    assert!(calls.contains("head-0000000003.tsq"), "{calls}");
    // Without a CA file the job says it is not checking signatures.
    assert!(se.contains("CA_FILE is not set"), "{se}");
}

#[test]
fn running_it_again_with_no_new_entry_sends_nothing() {
    let job = Job::new(3);
    let answer = crafted_answer(&job);
    let env = [
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("SHIM_ANSWER", s(&answer)),
    ];
    assert!(job.run(&env).status.success());
    let before = job.calls();
    let out = job.run(&env);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("nothing new to stamp"));
    assert_eq!(job.calls(), before, "the second run sent something");
    assert_eq!(job.files(".tsr").len(), 1);
}

#[test]
fn a_new_entry_gets_its_own_anchor() {
    let job = Job::new(3);
    let answer = crafted_answer(&job);
    let url = ("AUTHORITY_URL", "https://authority.invalid/tsr");
    assert!(job
        .run(&[url, ("SHIM_ANSWER", s(&answer))])
        .status
        .success());
    append(&job.ledger, 2);
    let answer = crafted_answer(&job);
    let out = job.run(&[url, ("SHIM_ANSWER", s(&answer))]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(job.files(".tsr").len(), 2);
    assert!(text(&out.stdout).contains("head is seq 5"));
}

#[test]
fn it_does_not_anchor_a_ledger_that_does_not_verify() {
    let job = Job::new(4);
    // Break the chain: change a byte inside an entry.
    let raw = fs::read_to_string(&job.ledger).unwrap();
    let broken = raw.replacen("triaged", "reported", 1);
    assert_ne!(raw, broken);
    fs::write(&job.ledger, broken).unwrap();
    let answer = job.work.path().join("unused.tsr");
    fs::write(&answer, b"unused").unwrap();
    let out = job.run(&[
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("SHIM_ANSWER", s(&answer)),
    ]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("nothing was sent"),
        "{}",
        text(&out.stderr)
    );
    assert_eq!(job.calls(), "", "something was sent for a bad ledger");
    assert!(job.files(".tsr").is_empty());
}

#[test]
fn it_notices_a_cut_after_an_earlier_anchor_and_sends_nothing() {
    let job = Job::new(5);
    let answer = crafted_answer(&job);
    let url = ("AUTHORITY_URL", "https://authority.invalid/tsr");
    assert!(job
        .run(&[url, ("SHIM_ANSWER", s(&answer))])
        .status
        .success());
    let calls_before = job.calls();
    // Cut the last two entries off.
    let raw = fs::read_to_string(&job.ledger).unwrap();
    let kept: Vec<&str> = raw.lines().take(3).collect();
    fs::write(&job.ledger, format!("{}\n", kept.join("\n"))).unwrap();
    let out = job.run(&[url, ("SHIM_ANSWER", s(&answer))]);
    assert!(!out.status.success());
    assert_eq!(job.calls(), calls_before);
}

#[test]
fn a_silent_authority_leaves_the_request_and_fails_loudly() {
    let job = Job::new(3);
    let answer = crafted_answer(&job);
    let out = job.run(&[
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("SHIM_ANSWER", s(&answer)),
        ("SHIM_FAIL", "1"),
    ]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("did not answer"));
    assert!(job.files(".tsr").is_empty());
    assert!(job.anchors().join("head-0000000003.tsq").exists());
}

#[test]
fn an_answer_for_another_hash_is_refused() {
    let job = Job::new(3);
    let wrong = job.work.path().join("wrong.tsr");
    fs::write(
        &wrong,
        crafted_tsa_response(&Hex32::from_bytes([7; 32]), "20261202020841Z"),
    )
    .unwrap();
    let out = job.run(&[
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("SHIM_ANSWER", s(&wrong)),
    ]);
    assert!(!out.status.success());
    assert!(
        text(&out.stderr).contains("refused"),
        "{}",
        text(&out.stderr)
    );
    assert!(job.files(".tsr").is_empty());
}

#[test]
fn with_a_real_signature_and_a_ca_file_the_job_checks_it_and_copies_off_site() {
    let Some(authority) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let job = Job::new(4);
    let offsite = job.work.path().join("offsite");
    let out = job.run(&[
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("TSA_CNF", s(&authority.config_file())),
        ("CA_FILE", s(&authority.ca_file())),
        ("OFFSITE", s(&offsite)),
    ]);
    let (so, se) = (text(&out.stdout), text(&out.stderr));
    assert!(out.status.success(), "{so}\n{se}");
    assert!(!se.contains("CA_FILE is not set"), "{se}");
    assert!(so.contains("anchors copied to"), "{so}");
    assert!(
        fs::read_dir(&offsite).unwrap().any(|e| e
            .unwrap()
            .file_name()
            .to_string_lossy()
            .ends_with(".tsr")),
        "no token in the off-site copy"
    );
    // The off-site copy can stand in for the anchors folder when checking a cut ledger.
    let raw = fs::read_to_string(&job.ledger).unwrap();
    let kept: Vec<&str> = raw.lines().take(2).collect();
    fs::write(&job.ledger, format!("{}\n", kept.join("\n"))).unwrap();
    fs::remove_dir_all(job.anchors()).unwrap();
    let check = nancy(&[
        "ledger",
        "verify",
        s(&job.ledger),
        "--anchors",
        s(&offsite),
        "--ca-file",
        s(&authority.ca_file()),
    ]);
    assert!(!check.status.success(), "the cut was not caught");
}

#[test]
fn with_a_different_authoritys_certificate_the_job_refuses() {
    let (Some(real), Some(other)) = (LocalTsa::new(), LocalTsa::new()) else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let job = Job::new(3);
    // The first run uses the right certificate. The second asks to trust another authority.
    let url = ("AUTHORITY_URL", "https://authority.invalid/tsr");
    let ok = job.run(&[
        url,
        ("TSA_CNF", s(&real.config_file())),
        ("CA_FILE", s(&real.ca_file())),
    ]);
    assert!(ok.status.success(), "{}", text(&ok.stderr));
    let bad = job.run(&[
        url,
        ("TSA_CNF", s(&real.config_file())),
        ("CA_FILE", s(&other.ca_file())),
    ]);
    assert!(!bad.status.success());
    assert!(
        text(&bad.stderr).contains("do not verify"),
        "{}",
        text(&bad.stderr)
    );
}

#[test]
fn after_a_silent_authority_the_next_run_with_a_ca_file_still_works() {
    // Patch 20 (R-02): the failed run leaves a folder with a request and no anchor. Asking
    // `nancy ledger verify` to check that would now fail, so the job must not ask.
    let Some(authority) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let job = Job::new(3);
    let (config, ca) = (authority.config_file(), authority.ca_file());
    let env = [
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("TSA_CNF", s(&config)),
        ("CA_FILE", s(&ca)),
    ];
    let mut silent = env.to_vec();
    silent.push(("SHIM_FAIL", "1"));
    assert!(!job.run(&silent).status.success());
    let out = job.run(&env);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(job.files(".tsr").len(), 1);
}

#[test]
fn an_anchor_folder_replaced_by_proofs_alone_stops_the_job() {
    // Patch 20 (R-01): with an authority configured, a folder holding no token is not accepted.
    let Some(authority) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let job = Job::new(3);
    let forged = job.work.path().join("forged.ots");
    fs::write(
        &forged,
        crafted_ots_proof(&head_statement_hash(&job.ledger), Some(900_000)),
    )
    .unwrap();
    assert!(nancy(&[
        "ledger",
        "anchor",
        s(&job.ledger),
        "--method",
        "ots",
        "--proof",
        s(&forged)
    ])
    .status
    .success());
    let out = job.run(&[
        ("AUTHORITY_URL", "https://authority.invalid/tsr"),
        ("TSA_CNF", s(&authority.config_file())),
        ("CA_FILE", s(&authority.ca_file())),
    ]);
    assert!(!out.status.success());
    assert!(
        job.calls().is_empty(),
        "something was sent: {}",
        job.calls()
    );
}

#[test]
fn opentimestamps_is_stamped_pending_then_upgraded_beside_it() {
    let job = Job::new(3);
    let digest = head_statement_hash(&job.ledger);
    let pending = job.work.path().join("pending.ots");
    let finished = job.work.path().join("finished.ots");
    fs::write(&pending, crafted_ots_proof(&digest, None)).unwrap();
    fs::write(&finished, crafted_ots_proof(&digest, Some(123_456))).unwrap();

    let first = job.run(&[("OTS", "1"), ("OTS_PENDING", s(&pending))]);
    let (so, se) = (text(&first.stdout), text(&first.stderr));
    assert!(first.status.success(), "{so}\n{se}");
    assert!(so.contains("PENDING OpenTimestamps proof"), "{so}");
    assert!(so.contains("upgraded 0"), "{so}");
    assert_eq!(
        job.files(".ots")
            .iter()
            .filter(|n| n.contains("-ots-"))
            .count(),
        1
    );

    // Later, Bitcoin has it: `ots upgrade` now returns the finished proof.
    let second = job.run(&[
        ("OTS", "1"),
        ("OTS_PENDING", s(&pending)),
        ("OTS_FINISHED", s(&finished)),
    ]);
    let (so, se) = (text(&second.stdout), text(&second.stderr));
    assert!(second.status.success(), "{so}\n{se}");
    assert!(so.contains("upgraded 1"), "{so}");
    let stored: Vec<String> = job
        .files(".ots")
        .into_iter()
        .filter(|n| n.contains("-ots-"))
        .collect();
    assert_eq!(
        stored.len(),
        2,
        "{stored:?}: the pending proof stays beside the finished one"
    );
    // The pending proof was not edited in place: the verifier would have refused.
    assert!(text(&second.stdout).contains("anchor"), "{so}");
}

#[test]
fn it_refuses_to_run_with_nothing_to_do() {
    let job = Job::new(2);
    let out = job.run(&[]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("nothing to do"));
    assert_eq!(job.calls(), "");
}

#[test]
fn it_refuses_to_run_without_a_ledger() {
    let job = Job::new(2);
    let out = Command::new("bash")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/anchor_job.sh"))
        .env("NANCY", env!("CARGO_BIN_EXE_nancy"))
        .env_remove("LEDGER")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("LEDGER"));
    drop(job);
}
