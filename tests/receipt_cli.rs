// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy receipt ...` end to end: the compiled binary, real files, real exit codes (Patch 14).

mod common;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};

use common::{crafted_ots_proof, scratch, vector, vector_path, LocalTsa, EVIDENCE_SHA256};
use nancy::ledger::Hex32;
use sha2::{Digest, Sha256};

fn nancy_in(dir: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_nancy"));
    command.current_dir(dir);
    command
}

fn run(dir: &Path, args: &[&str]) -> Output {
    nancy_in(dir).args(args).output().unwrap()
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// A scratch folder holding the evidence file and the vectors, written as the binary files the
/// tools would produce.
fn workspace() -> tempfile::TempDir {
    let dir = scratch();
    fs::copy(vector_path("evidence.txt"), dir.path().join("evidence.txt")).unwrap();
    for name in [
        "evidence.tsr",
        "rejected.tsr",
        "pending.ots",
        "bitcoin.ots",
        "evidence.tsq",
    ] {
        fs::write(dir.path().join(name), vector(name)).unwrap();
    }
    dir
}

fn listing(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|item| item.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

// ----- receipt hash ---------------------------------------------------------------------------

#[test]
fn hash_prints_the_sha256_alone_on_stdout() {
    let dir = workspace();
    let out = run(dir.path(), &["receipt", "hash", "evidence.txt"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), format!("{EVIDENCE_SHA256}\n"));
    let note = stderr(&out);
    assert!(note.contains("45 bytes read"), "{note}");
    assert!(note.contains("not copied or stored"), "{note}");
    // The name of the file is not printed anywhere.
    assert!(!note.contains("evidence.txt") && !stdout(&out).contains("evidence.txt"));
}

#[test]
fn hash_of_a_large_file_matches_a_single_pass() {
    let dir = scratch();
    let data: Vec<u8> = (0..5 * 1024 * 1024 + 123u32)
        .map(|n| (n % 251) as u8)
        .collect();
    let path = dir.path().join("big.bin");
    fs::write(&path, &data).unwrap();
    let out = run(dir.path(), &["receipt", "hash", path.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(
        stdout(&out).trim(),
        Hex32::from_bytes(Sha256::digest(&data).into()).to_string()
    );
    assert!(stderr(&out).contains(&format!("{} bytes read", data.len())));
}

#[test]
fn hash_writes_nothing_and_leaves_the_file_alone() {
    // Red line 2: hashing keeps the hash and nothing else. Run it from one folder on a file in
    // another and check neither folder gained or lost a file and the file did not change.
    let files = workspace();
    let cwd = scratch();
    let target = files.path().join("evidence.txt");
    let before_files = listing(files.path());
    let before_bytes = fs::read(&target).unwrap();
    let before_modified = fs::metadata(&target).unwrap().modified().unwrap();
    let out = run(cwd.path(), &["receipt", "hash", target.to_str().unwrap()]);
    assert!(out.status.success());
    assert_eq!(listing(cwd.path()), Vec::<String>::new());
    assert_eq!(listing(files.path()), before_files);
    assert_eq!(fs::read(&target).unwrap(), before_bytes);
    assert_eq!(
        fs::metadata(&target).unwrap().modified().unwrap(),
        before_modified
    );
}

#[test]
fn hash_reads_standard_input_for_a_dash() {
    let dir = scratch();
    let mut child = nancy_in(dir.path())
        .args(["receipt", "hash", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b"abc").unwrap();
    }
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success());
    assert_eq!(
        stdout(&out).trim(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}

#[test]
fn hash_refuses_a_directory_and_a_missing_file() {
    let dir = scratch();
    let out = run(dir.path(), &["receipt", "hash", "."]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("directory"), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    let out = run(dir.path(), &["receipt", "hash", "nothing-here"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(stdout(&out), "");
}

// ----- receipt stamp --------------------------------------------------------------------------

#[test]
fn stamp_tsa_writes_the_request_openssl_would_and_says_nancy_sends_nothing() {
    let dir = workspace();
    let out = run(
        dir.path(),
        &[
            "receipt",
            "stamp",
            EVIDENCE_SHA256,
            "--method",
            "tsa",
            "--request-out",
            "r.tsq",
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        fs::read(dir.path().join("r.tsq")).unwrap(),
        vector("evidence.tsq")
    );
    let text = stdout(&out);
    assert!(text.contains("Nancy sends nothing"), "{text}");
    assert!(text.contains("curl"), "{text}");
    assert!(text.contains("application/timestamp-query"), "{text}");
    assert!(text.contains("$AUTHORITY_URL"), "{text}");
}

#[test]
fn stamp_tsa_names_the_request_after_the_hash_by_default_and_never_overwrites() {
    let dir = scratch();
    let args = ["receipt", "stamp", EVIDENCE_SHA256, "--method", "tsa"];
    assert!(run(dir.path(), &args).status.success());
    let default = dir.path().join(format!("{}.tsq", &EVIDENCE_SHA256[..16]));
    assert_eq!(fs::read(&default).unwrap(), vector("evidence.tsq"));
    fs::write(&default, b"mine").unwrap();
    let again = run(dir.path(), &args);
    assert_eq!(again.status.code(), Some(1));
    assert_eq!(fs::read(&default).unwrap(), b"mine");
}

#[test]
fn stamp_rejects_a_bad_hash_a_bad_method_and_lonely_options() {
    let dir = scratch();
    for args in [
        &["receipt", "stamp", "ABC", "--method", "tsa"][..],
        &[
            "receipt",
            "stamp",
            &EVIDENCE_SHA256.to_uppercase(),
            "--method",
            "tsa",
        ],
        &["receipt", "stamp", EVIDENCE_SHA256, "--method", "pgp"],
        &["receipt", "stamp", EVIDENCE_SHA256],
        &[
            "receipt",
            "stamp",
            EVIDENCE_SHA256,
            "--method",
            "tsa",
            "--out",
            "x",
        ],
        &[
            "receipt",
            "stamp",
            EVIDENCE_SHA256,
            "--method",
            "tsa",
            "--response",
            "x",
        ],
    ] {
        let out = run(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
    }
    assert_eq!(listing(dir.path()), Vec::<String>::new());
}

#[test]
fn stamp_keeps_a_good_response_as_the_receipt_privately() {
    let dir = workspace();
    let out = run(
        dir.path(),
        &[
            "receipt",
            "stamp",
            EVIDENCE_SHA256,
            "--method",
            "tsa",
            "--response",
            "evidence.tsr",
            "--out",
            "receipt.tsr",
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        fs::read(dir.path().join("receipt.tsr")).unwrap(),
        vector("evidence.tsr")
    );
    let text = stdout(&out);
    assert!(text.contains("2026-12-02T02:08:41Z"), "{text}");
    assert!(
        text.contains("has not checked the authority's signature"),
        "{text}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(dir.path().join("receipt.tsr"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn stamp_refuses_a_rejection_a_response_for_another_hash_and_the_wrong_method() {
    let dir = workspace();
    let other = "11".repeat(32);
    for (hash, response, method, expect) in [
        (EVIDENCE_SHA256, "rejected.tsr", "tsa", "did not grant"),
        (other.as_str(), "evidence.tsr", "tsa", "another hash"),
        (
            EVIDENCE_SHA256,
            "pending.ots",
            "tsa",
            "OpenTimestamps proof",
        ),
        (EVIDENCE_SHA256, "evidence.tsr", "ots", "RFC 3161"),
        (
            EVIDENCE_SHA256,
            "evidence.tsq",
            "tsa",
            "not shaped as expected",
        ),
    ] {
        let out = run(
            dir.path(),
            &[
                "receipt",
                "stamp",
                hash,
                "--method",
                method,
                "--response",
                response,
                "--out",
                "r",
            ],
        );
        assert_eq!(out.status.code(), Some(1), "{response}");
        assert!(
            stderr(&out).contains(expect),
            "{response}: {}",
            stderr(&out)
        );
        assert!(
            !dir.path().join("r").exists(),
            "{response} left a receipt behind"
        );
    }
}

#[test]
fn stamp_never_overwrites_a_receipt() {
    let dir = workspace();
    fs::write(dir.path().join("mine.tsr"), b"keep me").unwrap();
    let out = run(
        dir.path(),
        &[
            "receipt",
            "stamp",
            EVIDENCE_SHA256,
            "--method",
            "tsa",
            "--response",
            "evidence.tsr",
            "--out",
            "mine.tsr",
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("does not overwrite"),
        "{}",
        stderr(&out)
    );
    assert_eq!(fs::read(dir.path().join("mine.tsr")).unwrap(), b"keep me");
}

#[test]
fn stamp_ots_explains_the_client_and_writes_nothing_then_keeps_a_pending_proof() {
    let dir = workspace();
    let before = listing(dir.path());
    let out = run(
        dir.path(),
        &["receipt", "stamp", EVIDENCE_SHA256, "--method", "ots"],
    );
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("ots stamp FILE"), "{text}");
    assert!(text.contains("only the file's SHA-256"), "{text}");
    assert_eq!(listing(dir.path()), before);

    let out = run(
        dir.path(),
        &[
            "receipt",
            "stamp",
            EVIDENCE_SHA256,
            "--method",
            "ots",
            "--response",
            "pending.ots",
            "--out",
            "r.ots",
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("PENDING"), "{text}");
    assert!(text.contains("ots upgrade"), "{text}");
    assert_eq!(
        fs::read(dir.path().join("r.ots")).unwrap(),
        vector("pending.ots")
    );
}

// ----- receipt verify -------------------------------------------------------------------------

#[test]
fn verify_matches_the_original_file_and_fails_for_a_modified_one() {
    let dir = workspace();
    let out = run(
        dir.path(),
        &["receipt", "verify", "evidence.tsr", "evidence.txt"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("MATCH"), "{text}");
    assert!(text.contains("2026-12-02T02:08:41Z"), "{text}");
    // Said plainly: the signature was not checked, and what a receipt does not show.
    assert!(text.contains("signature: NOT CHECKED"), "{text}");
    assert!(text.contains("does not show who made the file"), "{text}");

    fs::write(
        dir.path().join("evidence.txt"),
        b"nancy synthetic evidence file: changed\n",
    )
    .unwrap();
    let out = run(
        dir.path(),
        &["receipt", "verify", "evidence.tsr", "evidence.txt"],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("MISMATCH"), "{}", stderr(&out));
    assert!(!stdout(&out).contains("MATCH"));
}

#[test]
fn verify_catches_a_single_added_byte_and_a_single_removed_byte() {
    let dir = workspace();
    let original = fs::read(dir.path().join("evidence.txt")).unwrap();
    for changed in [
        [original.clone(), vec![b' ']].concat(),
        original[..original.len() - 1].to_vec(),
        original.iter().map(|b| b ^ 1).collect(),
        Vec::new(),
    ] {
        fs::write(dir.path().join("evidence.txt"), &changed).unwrap();
        let out = run(
            dir.path(),
            &["receipt", "verify", "evidence.tsr", "evidence.txt"],
        );
        assert_eq!(out.status.code(), Some(1));
    }
}

#[test]
fn verify_reads_the_file_from_standard_input() {
    let dir = workspace();
    let mut child = nancy_in(dir.path())
        .args(["receipt", "verify", "evidence.tsr", "-"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    {
        use std::io::Write;
        let data = fs::read(dir.path().join("evidence.txt")).unwrap();
        child.stdin.take().unwrap().write_all(&data).unwrap();
    }
    assert!(child.wait_with_output().unwrap().status.success());
}

#[test]
fn verify_says_when_an_opentimestamps_proof_is_pending_and_when_it_lists_bitcoin() {
    let dir = workspace();
    let out = run(
        dir.path(),
        &["receipt", "verify", "pending.ots", "evidence.txt"],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("MATCH"), "{text}");
    assert!(
        text.contains("PENDING: no time is established yet"),
        "{text}"
    );
    assert!(text.contains("ots upgrade"), "{text}");
    assert!(text.contains("chain:     NOT CHECKED"), "{text}");

    let out = run(
        dir.path(),
        &["receipt", "verify", "bitcoin.ots", "evidence.txt"],
    );
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(text.contains("Bitcoin block 123456"), "{text}");
    assert!(text.contains("not checked against the chain"), "{text}");
    assert!(text.contains("ots verify -f FILE RECEIPT"), "{text}");
}

#[test]
fn verify_fails_for_a_modified_file_against_an_opentimestamps_proof_too() {
    let dir = workspace();
    fs::write(dir.path().join("evidence.txt"), b"other\n").unwrap();
    for receipt in ["pending.ots", "bitcoin.ots"] {
        let out = run(dir.path(), &["receipt", "verify", receipt, "evidence.txt"]);
        assert_eq!(out.status.code(), Some(1), "{receipt}");
    }
}

#[test]
fn verify_refuses_things_that_are_not_receipts() {
    let dir = workspace();
    for not_a_receipt in ["evidence.txt", "evidence.tsq", "rejected.tsr"] {
        let out = run(
            dir.path(),
            &["receipt", "verify", not_a_receipt, "evidence.txt"],
        );
        assert_eq!(out.status.code(), Some(1), "{not_a_receipt}");
        assert!(!stdout(&out).contains("MATCH"), "{not_a_receipt}");
    }
    let out = run(
        dir.path(),
        &["receipt", "verify", "missing.tsr", "evidence.txt"],
    );
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn verify_with_a_ca_file_checks_the_signature_with_openssl() {
    if LocalTsa::new().is_none() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = workspace();
    let ca = vector_path("test-ca.crt");
    let out = run(
        dir.path(),
        &[
            "receipt",
            "verify",
            "evidence.tsr",
            "evidence.txt",
            "--ca-file",
            ca.to_str().unwrap(),
        ],
    );
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("signature: OK"), "{text}");
    assert!(!text.contains("NOT CHECKED"), "{text}");
}

#[test]
fn verify_with_the_wrong_trust_root_fails() {
    if LocalTsa::new().is_none() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    let dir = workspace();
    // The signer's own certificate is not a certificate authority for itself.
    let wrong = vector_path("test-tsa.crt");
    let out = run(
        dir.path(),
        &[
            "receipt",
            "verify",
            "evidence.tsr",
            "evidence.txt",
            "--ca-file",
            wrong.to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("SIGNATURE NOT VALID"),
        "{}",
        stderr(&out)
    );

    // Another authority altogether.
    let other = LocalTsa::new().unwrap();
    let out = run(
        dir.path(),
        &[
            "receipt",
            "verify",
            "evidence.tsr",
            "evidence.txt",
            "--ca-file",
            other.ca_file().to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn verify_with_a_ca_file_does_not_trust_a_token_whose_bytes_were_changed() {
    if LocalTsa::new().is_none() {
        eprintln!("skipped: openssl is not installed");
        return;
    }
    // Change one byte in the signed time (the year's last digit). Nancy still reads it, and
    // still matches the hash; only the signature check can tell, which is the point of it.
    let dir = workspace();
    let mut token = vector("evidence.tsr");
    let at = token
        .windows(15)
        .position(|w| w == b"20261202020841Z")
        .expect("the time is in the token as text");
    token[at + 3] = b'7';
    fs::write(dir.path().join("forged.tsr"), &token).unwrap();
    let plain = run(
        dir.path(),
        &["receipt", "verify", "forged.tsr", "evidence.txt"],
    );
    assert!(plain.status.success(), "{}", stderr(&plain));
    assert!(
        stdout(&plain).contains("2027-12-02T02:08:41Z"),
        "{}",
        stdout(&plain)
    );
    let ca = vector_path("test-ca.crt");
    let checked = run(
        dir.path(),
        &[
            "receipt",
            "verify",
            "forged.tsr",
            "evidence.txt",
            "--ca-file",
            ca.to_str().unwrap(),
        ],
    );
    assert_eq!(checked.status.code(), Some(1));
    assert!(
        stderr(&checked).contains("SIGNATURE NOT VALID"),
        "{}",
        stderr(&checked)
    );
}

#[test]
fn a_ca_file_with_an_opentimestamps_proof_is_a_clear_error() {
    let dir = workspace();
    let ca = vector_path("test-ca.crt");
    let out = run(
        dir.path(),
        &[
            "receipt",
            "verify",
            "pending.ots",
            "evidence.txt",
            "--ca-file",
            ca.to_str().unwrap(),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("ots verify"), "{}", stderr(&out));
}

#[test]
fn a_whole_round_trip_with_a_local_authority_for_a_file_of_our_own() {
    let Some(tsa) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let dir = scratch();
    let file = dir.path().join("photo.bin");
    fs::write(&file, vec![7u8; 100_000]).unwrap();

    let hash = stdout(&run(dir.path(), &["receipt", "hash", "photo.bin"]))
        .trim()
        .to_string();
    assert!(run(
        dir.path(),
        &[
            "receipt",
            "stamp",
            &hash,
            "--method",
            "tsa",
            "--request-out",
            "q.tsq"
        ]
    )
    .status
    .success());
    // Here the person sends the request. The test plays the authority.
    tsa.answer(&dir.path().join("q.tsq"), &dir.path().join("a.tsr"));
    let kept = run(
        dir.path(),
        &[
            "receipt",
            "stamp",
            &hash,
            "--method",
            "tsa",
            "--response",
            "a.tsr",
            "--out",
            "r.tsr",
        ],
    );
    assert!(kept.status.success(), "{}", stderr(&kept));
    let ca = tsa.ca_file();
    let args = [
        "receipt",
        "verify",
        "r.tsr",
        "photo.bin",
        "--ca-file",
        ca.to_str().unwrap(),
    ];
    let out = run(dir.path(), &args);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("signature: OK"));

    let mut changed = fs::read(&file).unwrap();
    changed[50_000] ^= 1;
    fs::write(&file, changed).unwrap();
    assert_eq!(run(dir.path(), &args).status.code(), Some(1));
}

#[test]
fn a_crafted_opentimestamps_proof_for_our_own_file_round_trips_through_the_cli() {
    let dir = scratch();
    fs::write(dir.path().join("f"), b"some file").unwrap();
    let hash = stdout(&run(dir.path(), &["receipt", "hash", "f"]))
        .trim()
        .to_string();
    let digest = hash.parse().unwrap();
    fs::write(dir.path().join("f.ots"), crafted_ots_proof(&digest, None)).unwrap();
    let out = run(dir.path(), &["receipt", "verify", "f.ots", "f"]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("PENDING"));
}
