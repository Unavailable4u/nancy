// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ledger anchoring end to end (Patch 14, ADR-0010): the compiled binary, real ledgers, real
//! files. The point of anchoring is the attack the chain alone cannot see, so most of these tests
//! are that attack: entries cut off the end, or the ledger rewritten, after an anchor was made.
//!
//! Where a test is about anchors and not about authorities, the "answer" is a structurally valid
//! response with no signature (`common::crafted_tsa_response`); Nancy reads the structure only.
//! The tests with a real signature make a throwaway authority with `openssl` and skip if it is
//! not installed.

mod common;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use common::{crafted_ots_proof, crafted_tsa_response, scratch, LocalTsa};
use nancy::ledger::{Hex32, Ledger};
use nancy::receipt::statement::Subject;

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

fn s(path: &Path) -> &str {
    path.to_str().unwrap()
}

const COMMITMENT: &str = "b3cc0475bb78a5026098858e9889acf666d31062d513d303314eca31d36e72f2";
const EVENTS: [&str; 4] = ["reported", "triaged", "promoted", "request_sent"];

/// A ledger of `count` entries (genesis included) at `dir/name`.
fn make_ledger(dir: &Path, name: &str, count: usize) -> PathBuf {
    let path = dir.join(name);
    assert!(run(&["ledger", "init", s(&path)]).status.success());
    append(&path, count - 1);
    path
}

fn append(path: &Path, more: usize) {
    let case = stdout(&run(&["ledger", "new-case-id"])).trim().to_string();
    for n in 0..more {
        let out = run(&[
            "ledger",
            "append",
            s(path),
            "--case-id",
            &case,
            "--event",
            EVENTS[n % EVENTS.len()],
            "--role",
            "system",
            "--commitment",
            COMMITMENT,
        ]);
        assert!(out.status.success(), "{}", stderr(&out));
    }
}

fn entries(path: &Path) -> Vec<nancy::ledger::Entry> {
    Ledger::open(path).entries().unwrap()
}

/// The statement hash of the entry at `seq`: what an authority would be asked to stamp.
fn statement_hash(path: &Path, seq: usize) -> Hex32 {
    let entry = &entries(path)[seq];
    Subject {
        seq: entry.seq,
        entry_hash: entry.entry_hash,
    }
    .statement_hash()
}

/// Anchor entry `seq` of `ledger` with a crafted time-stamp response, through the real CLI.
fn anchor_tsa(ledger: &Path, seq: usize) -> Output {
    let answer = ledger.with_extension(format!("answer{seq}.tsr"));
    fs::write(
        &answer,
        crafted_tsa_response(&statement_hash(ledger, seq), "20261202020841Z"),
    )
    .unwrap();
    run(&[
        "ledger",
        "anchor",
        s(ledger),
        "--method",
        "tsa",
        "--proof",
        s(&answer),
    ])
}

fn anchors_of(ledger: &Path) -> PathBuf {
    nancy::receipt::anchor::anchors_dir_for(ledger)
}

fn lines_of(path: &Path) -> Vec<Vec<u8>> {
    fs::read(path)
        .unwrap()
        .split_inclusive(|&b| b == b'\n')
        .map(<[u8]>::to_vec)
        .collect()
}

fn cut_to(path: &Path, keep: usize) {
    fs::write(path, lines_of(path)[..keep].concat()).unwrap();
}

// ----- step one: the statement ----------------------------------------------------------------

#[test]
fn anchor_without_a_proof_writes_the_statement_and_the_request_and_sends_nothing() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    let out = run(&["ledger", "anchor", s(&ledger), "--method", "tsa"]);
    assert!(out.status.success(), "{}", stderr(&out));

    let head = entries(&ledger).pop().unwrap();
    let folder = anchors_of(&ledger);
    let statement = fs::read_to_string(folder.join("head-0000000003.statement")).unwrap();
    assert_eq!(
        statement,
        format!(
            "nancy-ledger-head v1\nseq: 3\nentry_hash: {}\n",
            head.entry_hash
        )
    );
    let request = fs::read(folder.join("head-0000000003.tsq")).unwrap();
    assert_eq!(
        request,
        nancy::receipt::tsa::build_request(&statement_hash(&ledger, 3))
    );

    let text = stdout(&out);
    assert!(text.contains("Nancy sends nothing"), "{text}");
    assert!(text.contains("curl"), "{text}");
    assert!(
        text.contains(&statement_hash(&ledger, 3).to_string()),
        "{text}"
    );
    // Nothing is recorded as an anchor yet.
    assert!(!fs::read_dir(&folder).unwrap().any(|e| e
        .unwrap()
        .file_name()
        .to_string_lossy()
        .ends_with(".json")));
}

#[test]
fn anchor_step_one_for_opentimestamps_names_the_client_and_writes_no_request() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    let out = run(&["ledger", "anchor", s(&ledger), "--method", "ots"]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("ots stamp"), "{text}");
    assert!(text.contains("PENDING"), "{text}");
    let folder = anchors_of(&ledger);
    assert!(folder.join("head-0000000002.statement").exists());
    assert!(!folder.join("head-0000000002.tsq").exists());
}

#[test]
fn step_one_is_repeatable_and_refuses_a_ledger_that_does_not_verify() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    for _ in 0..2 {
        assert!(run(&["ledger", "anchor", s(&ledger), "--method", "tsa"])
            .status
            .success());
    }
    // Break the chain: change a byte inside the second entry.
    let mut raw = fs::read(&ledger).unwrap();
    let at = lines_of(&ledger)[0].len() + 20;
    raw[at] ^= 1;
    fs::write(&ledger, raw).unwrap();
    let out = run(&["ledger", "anchor", s(&ledger), "--method", "tsa"]);
    assert_eq!(out.status.code(), Some(1));
}

// ----- step two: storing the answer -----------------------------------------------------------

#[test]
fn a_stored_anchor_passes_verify_and_is_reported() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    let out = anchor_tsa(&ledger, 3);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("stored: anchor of seq 3"), "{text}");
    assert!(text.contains("2026-12-02T02:08:41Z"), "{text}");

    let out = run(&["ledger", "verify", s(&ledger)]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("4 entries, no problems found"), "{text}");
    assert!(text.contains("anchors: 1 in"), "{text}");
    assert!(
        text.contains("every anchored entry is in the chain"),
        "{text}"
    );
    assert!(
        text.contains("latest anchor: seq 3 (tsa, stated 2026-12-02T02:08:41Z)"),
        "{text}"
    );
    // Honest about what was not checked.
    assert!(
        text.contains("signatures not checked for 1 anchors"),
        "{text}"
    );
    assert!(text.contains("after seq 3, the latest anchor"), "{text}");
}

#[test]
fn the_anchor_is_two_files_with_private_permissions_in_a_private_folder() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(anchor_tsa(&ledger, 2).status.success());
    let folder = anchors_of(&ledger);
    let names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        names.iter().filter(|n| n.ends_with(".tsr")).count(),
        1,
        "{names:?}"
    );
    assert_eq!(
        names.iter().filter(|n| n.ends_with(".json")).count(),
        1,
        "{names:?}"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&folder).unwrap().permissions().mode() & 0o777,
            0o700
        );
        for name in &names {
            let mode = fs::metadata(folder.join(name))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
    }
    // The record is canonical JSON and names the entry, never a payload.
    let record = names.iter().find(|n| n.ends_with(".json")).unwrap();
    let text = fs::read_to_string(folder.join(record)).unwrap();
    assert!(text.starts_with("{\"entry_hash\":\""), "{text}");
    assert!(text.contains("\"seq\":2"), "{text}");
}

#[test]
fn storing_the_same_answer_twice_is_harmless() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(anchor_tsa(&ledger, 2).status.success());
    let again = anchor_tsa(&ledger, 2);
    assert!(again.status.success(), "{}", stderr(&again));
    assert!(
        stdout(&again).contains("already stored"),
        "{}",
        stdout(&again)
    );
    let verify = run(&["ledger", "verify", s(&ledger)]);
    assert!(
        stdout(&verify).contains("anchors: 1 in"),
        "{}",
        stdout(&verify)
    );
}

#[test]
fn an_answer_for_something_else_is_refused_and_stores_nothing() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    let other = dir.path().join("other.tsr");
    fs::write(
        &other,
        crafted_tsa_response(&Hex32::from_bytes([1; 32]), "20261202020841Z"),
    )
    .unwrap();
    let out = run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "tsa",
        "--proof",
        s(&other),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("does not cover any entry of this ledger"),
        "{}",
        stderr(&out)
    );
    assert!(!anchors_of(&ledger).exists());
}

#[test]
fn an_answer_of_the_wrong_method_or_a_rejection_is_refused() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    let digest = statement_hash(&ledger, 2);
    let ots = dir.path().join("p.ots");
    fs::write(&ots, crafted_ots_proof(&digest, None)).unwrap();
    let out = run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "tsa",
        "--proof",
        s(&ots),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("OpenTimestamps proof"),
        "{}",
        stderr(&out)
    );

    let rejected = dir.path().join("rejected.tsr");
    fs::write(&rejected, common::vector("rejected.tsr")).unwrap();
    let out = run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "tsa",
        "--proof",
        s(&rejected),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("did not grant"), "{}", stderr(&out));
    assert!(!anchors_of(&ledger).exists());
}

#[test]
fn an_older_entry_can_be_anchored_and_the_newer_ones_are_said_to_be_uncovered() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 6);
    let out = anchor_tsa(&ledger, 2);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("3 entries"), "{}", stdout(&out));
    assert!(stdout(&out).contains("not covered"), "{}", stdout(&out));
}

// ----- the attacks ----------------------------------------------------------------------------

#[test]
fn without_anchors_removing_the_end_is_still_invisible_and_the_note_says_so() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);
    cut_to(&ledger, 3);
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert!(out.status.success());
    let text = stdout(&out);
    assert!(
        text.contains("cannot see entries removed from the end"),
        "{text}"
    );
    assert!(text.contains("no anchors found"), "{text}");
}

#[test]
fn entries_cut_off_behind_an_anchor_are_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 6);
    assert!(anchor_tsa(&ledger, 5).status.success());
    assert!(run(&["ledger", "verify", s(&ledger)]).status.success());

    cut_to(&ledger, 4); // seq 0..=3 remain; the anchor covers seq 5
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(
        text.contains("the ledger ends at seq 3, but an anchor covers seq 5"),
        "{text}"
    );
    assert!(
        text.contains("2 entries have been removed from the end"),
        "{text}"
    );
    // The chain itself is fine, and the output says so before it says what is wrong.
    assert!(
        stdout(&out).contains("4 entries, no problems found"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn cutting_off_every_entry_but_the_first_is_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    assert!(anchor_tsa(&ledger, 3).status.success());
    cut_to(&ledger, 1);
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("3 entries have been removed"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_cut_that_leaves_the_anchored_entry_in_place_is_not_seen_and_the_note_says_where_the_line_is() {
    // The limit, stated: the check is as fresh as the latest anchor.
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 6);
    assert!(anchor_tsa(&ledger, 2).status.success());
    cut_to(&ledger, 4);
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("after seq 2, the latest anchor"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn appending_after_an_anchor_is_fine() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(anchor_tsa(&ledger, 2).status.success());
    append(&ledger, 3);
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("6 entries, no problems found"),
        "{}",
        stdout(&out)
    );
    assert!(
        stdout(&out).contains("latest anchor: seq 2"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn a_ledger_rewritten_to_the_same_length_is_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);
    assert!(anchor_tsa(&ledger, 4).status.success());
    // Another, perfectly valid, ledger of the same length takes the original's place.
    let forged = make_ledger(dir.path(), "forged.ledger.jsonl", 5);
    fs::copy(&forged, &ledger).unwrap();
    // The chain alone is satisfied (the new ledger is valid), but the anchor is not.
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("was rewritten"), "{}", stderr(&out));
    assert!(stderr(&out).contains("seq 4"), "{}", stderr(&out));
}

#[test]
fn a_ledger_rewritten_and_then_longer_is_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    assert!(anchor_tsa(&ledger, 3).status.success());
    let forged = make_ledger(dir.path(), "forged.ledger.jsonl", 7);
    fs::copy(&forged, &ledger).unwrap();
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("was rewritten"), "{}", stderr(&out));
}

#[test]
fn a_broken_chain_is_reported_as_before_and_anchors_are_not_consulted() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    assert!(anchor_tsa(&ledger, 3).status.success());
    let mut raw = fs::read(&ledger).unwrap();
    let at = lines_of(&ledger)[0].len() + 20;
    raw[at] ^= 1;
    fs::write(&ledger, raw).unwrap();
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("does not verify"), "{}", stderr(&out));
    assert!(!stdout(&out).contains("anchors:"), "{}", stdout(&out));
}

// ----- damage to the anchors themselves -------------------------------------------------------

fn only_file(folder: &Path, suffix: &str) -> PathBuf {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.to_string_lossy().ends_with(suffix))
        .collect();
    assert_eq!(found.len(), 1, "{found:?}");
    found.pop().unwrap()
}

fn verify_fails_with(ledger: &Path, expect: &str) {
    let out = run(&["ledger", "verify", s(ledger)]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains(expect),
        "wanted {expect:?} in {}",
        stderr(&out)
    );
}

#[test]
fn a_changed_proof_file_is_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(anchor_tsa(&ledger, 2).status.success());
    let proof = only_file(&anchors_of(&ledger), ".tsr");
    let mut bytes = fs::read(&proof).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&proof, bytes).unwrap();
    verify_fails_with(&ledger, "has changed since it was stored");
}

#[test]
fn a_missing_proof_file_is_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(anchor_tsa(&ledger, 2).status.success());
    fs::remove_file(only_file(&anchors_of(&ledger), ".tsr")).unwrap();
    verify_fails_with(&ledger, "is missing");
}

#[test]
fn a_record_edited_to_name_another_entry_is_seen() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);
    assert!(anchor_tsa(&ledger, 2).status.success());
    let record = only_file(&anchors_of(&ledger), ".json");
    let text = fs::read_to_string(&record).unwrap();
    // Point the anchor at the head instead, hoping to make it look like the ledger is longer.
    fs::write(&record, text.replace("\"seq\":2", "\"seq\":4")).unwrap();
    verify_fails_with(&ledger, "does not cover the statement");
}

#[test]
fn a_record_that_points_outside_the_folder_or_is_garbage_is_refused_not_followed() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(anchor_tsa(&ledger, 2).status.success());
    let folder = anchors_of(&ledger);
    let record = only_file(&folder, ".json");
    let text = fs::read_to_string(&record).unwrap();
    let name = only_file(&folder, ".tsr")
        .file_name()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    fs::write(
        dir.path().join("elsewhere.tsr"),
        fs::read(folder.join(&name)).unwrap(),
    )
    .unwrap();
    fs::write(&record, text.replace(&name, "../elsewhere.tsr")).unwrap();
    verify_fails_with(&ledger, "outside the anchor folder");

    fs::write(&record, "not json at all").unwrap();
    verify_fails_with(&ledger, "is not valid JSON");
    fs::write(&record, "").unwrap();
    verify_fails_with(&ledger, "anchor record");
}

#[test]
fn problems_are_listed_for_every_bad_anchor_and_good_ones_are_counted() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 6);
    assert!(anchor_tsa(&ledger, 2).status.success());
    assert!(anchor_tsa(&ledger, 5).status.success());
    cut_to(&ledger, 4);
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert_eq!(out.status.code(), Some(1));
    let text = stderr(&out);
    assert!(text.contains("1 of 2 anchors"), "{text}");
    assert!(text.contains("(1 do)"), "{text}");
}

// ----- a copy of the anchors kept elsewhere ---------------------------------------------------

#[test]
fn a_copy_of_the_anchors_kept_elsewhere_defeats_deleting_the_folder() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 6);
    assert!(anchor_tsa(&ledger, 5).status.success());
    // Keep a copy somewhere the attacker cannot reach, then the attacker cuts the ledger and
    // deletes the folder next to it.
    let safe = dir.path().join("safe-copy");
    fs::create_dir(&safe).unwrap();
    for item in fs::read_dir(anchors_of(&ledger)).unwrap() {
        let item = item.unwrap();
        fs::copy(item.path(), safe.join(item.file_name())).unwrap();
    }
    cut_to(&ledger, 3);
    fs::remove_dir_all(anchors_of(&ledger)).unwrap();

    let blind = run(&["ledger", "verify", s(&ledger)]);
    assert!(
        blind.status.success(),
        "the folder is gone, so nothing is seen"
    );
    assert!(
        stdout(&blind).contains("no anchors found"),
        "{}",
        stdout(&blind)
    );

    let out = run(&["ledger", "verify", s(&ledger), "--anchors", s(&safe)]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("3 entries have been removed"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn naming_an_anchor_folder_that_does_not_exist_is_an_error_not_a_pass() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    let out = run(&[
        "ledger",
        "verify",
        s(&ledger),
        "--anchors",
        s(&dir.path().join("typo")),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr(&out).contains("does not exist"), "{}", stderr(&out));
}

// ----- OpenTimestamps -------------------------------------------------------------------------

#[test]
fn a_pending_opentimestamps_anchor_guards_against_truncation_and_says_it_is_pending() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);
    let proof = dir.path().join("head.ots");
    fs::write(&proof, crafted_ots_proof(&statement_hash(&ledger, 4), None)).unwrap();
    let out = run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "ots",
        "--proof",
        s(&proof),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("PENDING"), "{}", stdout(&out));

    let out = run(&["ledger", "verify", s(&ledger)]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("0 time-stamp, 1 OpenTimestamps"), "{text}");
    assert!(text.contains("pending: no time established yet"), "{text}");
    assert!(text.contains("ots upgrade"), "{text}");

    cut_to(&ledger, 3);
    verify_fails_with(&ledger, "2 entries have been removed");
}

#[test]
fn an_upgraded_opentimestamps_proof_is_stored_beside_the_pending_one_and_reported_as_bitcoin() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    let digest = statement_hash(&ledger, 3);
    for (name, height) in [("pending.ots", None), ("done.ots", Some(901_234u64))] {
        let proof = dir.path().join(name);
        fs::write(&proof, crafted_ots_proof(&digest, height)).unwrap();
        let out = run(&[
            "ledger",
            "anchor",
            s(&ledger),
            "--method",
            "ots",
            "--proof",
            s(&proof),
        ]);
        assert!(out.status.success(), "{}", stderr(&out));
    }
    let out = run(&["ledger", "verify", s(&ledger)]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(text.contains("anchors: 2 in"), "{text}");
    assert!(text.contains("Bitcoin block 901234"), "{text}");
    // Both proofs cover the same entry. The one with a time wins whatever order the folder is
    // listed in (this used to depend on the proofs' hashes, so it failed about half the time).
    assert!(
        text.contains("latest anchor: seq 3 (ots, Bitcoin block 901234)"),
        "{text}"
    );
}

// ----- a real signature -----------------------------------------------------------------------

#[test]
fn a_whole_anchoring_round_trip_with_a_real_signature() {
    let Some(tsa) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);

    // Step one, then the person sends the request (here, the test plays the authority).
    assert!(run(&["ledger", "anchor", s(&ledger), "--method", "tsa"])
        .status
        .success());
    let request = anchors_of(&ledger).join("head-0000000004.tsq");
    let answer = dir.path().join("answer.tsr");
    tsa.answer(&request, &answer);

    // Step two.
    let out = run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "tsa",
        "--proof",
        s(&answer),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));

    // With the authority's certificate, the signature is checked too.
    let ca = tsa.ca_file();
    let out = run(&["ledger", "verify", s(&ledger), "--ca-file", s(&ca)]);
    assert!(out.status.success(), "{}", stderr(&out));
    let text = stdout(&out);
    assert!(
        text.contains("every anchored entry is in the chain"),
        "{text}"
    );
    assert!(!text.contains("signatures not checked"), "{text}");

    // Another authority's certificate does not vouch for it.
    let stranger = LocalTsa::new().unwrap();
    let out = run(&[
        "ledger",
        "verify",
        s(&ledger),
        "--ca-file",
        s(&stranger.ca_file()),
    ]);
    assert_eq!(out.status.code(), Some(1));
    assert!(
        stderr(&out).contains("signature is not valid"),
        "{}",
        stderr(&out)
    );

    // And the cut is seen, with the signature checked or not.
    cut_to(&ledger, 2);
    for extra in [vec![], vec!["--ca-file", s(&ca)]] {
        let mut args = vec!["ledger", "verify", s(&ledger)];
        args.extend(extra);
        let out = run(&args);
        assert_eq!(out.status.code(), Some(1));
        assert!(
            stderr(&out).contains("3 entries have been removed"),
            "{}",
            stderr(&out)
        );
    }
}

#[test]
fn replacing_the_anchors_with_forged_ones_for_a_rewritten_ledger_passes_alone_and_fails_with_a_ca_file(
) {
    // The attack the anchor folder cannot stop by itself: rewrite the ledger, then write anchors
    // that agree with the rewrite. A structurally valid response with no real signature will do.
    // What stops it is the signature check, which is why `--ca-file` exists.
    let Some(tsa) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);
    assert!(run(&["ledger", "anchor", s(&ledger), "--method", "tsa"])
        .status
        .success());
    let answer = dir.path().join("answer.tsr");
    tsa.answer(&anchors_of(&ledger).join("head-0000000004.tsq"), &answer);
    assert!(run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "tsa",
        "--proof",
        s(&answer)
    ])
    .status
    .success());

    // The attacker rewrites the ledger and the folder.
    let forged = make_ledger(dir.path(), "forged.ledger.jsonl", 5);
    fs::copy(&forged, &ledger).unwrap();
    fs::remove_dir_all(anchors_of(&ledger)).unwrap();
    assert!(anchor_tsa(&ledger, 4).status.success());

    let alone = run(&["ledger", "verify", s(&ledger)]);
    assert!(
        alone.status.success(),
        "this is the limit, and the docs say so"
    );
    assert!(
        stdout(&alone).contains("signatures not checked for 1 anchors"),
        "{}",
        stdout(&alone)
    );

    let checked = run(&[
        "ledger",
        "verify",
        s(&ledger),
        "--ca-file",
        s(&tsa.ca_file()),
    ]);
    assert_eq!(checked.status.code(), Some(1));
    assert!(
        stderr(&checked).contains("signature"),
        "{}",
        stderr(&checked)
    );
}

// ----- asking for a check must not pass without one (Patch 20, review findings R-01 and R-02) ----

#[test]
fn forged_opentimestamps_anchors_do_not_satisfy_a_ca_file() {
    // R-01. `--ca-file` is what stops a replaced anchor folder. It checks time-stamp tokens only,
    // so a folder holding nothing but OpenTimestamps proofs, which anyone can craft, must not
    // pass it.
    let Some(tsa) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 5);
    // The attacker's rewritten ledger, with a forged proof for its head and no token at all.
    let proof = dir.path().join("forged.ots");
    fs::write(
        &proof,
        crafted_ots_proof(&statement_hash(&ledger, 4), Some(900_000)),
    )
    .unwrap();
    assert!(run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "ots",
        "--proof",
        s(&proof)
    ])
    .status
    .success());

    let out = run(&[
        "ledger",
        "verify",
        s(&ledger),
        "--ca-file",
        s(&tsa.ca_file()),
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(
        stderr(&out).contains("no time-stamp token"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn a_ca_file_with_nothing_to_check_is_not_a_pass() {
    // R-02.
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    let ca = dir.path().join("ca.crt");
    fs::write(&ca, "not read, because there is nothing to check").unwrap();
    let out = run(&["ledger", "verify", s(&ledger), "--ca-file", s(&ca)]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("no anchors"), "{}", stderr(&out));
}

#[test]
fn a_named_anchor_folder_with_no_anchors_is_not_a_pass() {
    // R-02: pointing at the off-site copy and finding it empty (an unmounted share, a wrong
    // path) must not look like a check that passed.
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    let empty = dir.path().join("offsite");
    fs::create_dir(&empty).unwrap();
    let out = run(&["ledger", "verify", s(&ledger), "--anchors", s(&empty)]);
    assert_eq!(out.status.code(), Some(1), "{}", stdout(&out));
    assert!(stderr(&out).contains("no anchors"), "{}", stderr(&out));
}

#[test]
fn with_a_ca_file_the_stated_line_is_the_latest_checked_token() {
    // R-01: an unchecked proof further along the ledger must not move the line forward.
    let Some(tsa) = LocalTsa::new() else {
        eprintln!("skipped: openssl is not installed");
        return;
    };
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 3);
    assert!(run(&["ledger", "anchor", s(&ledger), "--method", "tsa"])
        .status
        .success());
    let answer = dir.path().join("answer.tsr");
    tsa.answer(&anchors_of(&ledger).join("head-0000000002.tsq"), &answer);
    assert!(run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "tsa",
        "--proof",
        s(&answer)
    ])
    .status
    .success());
    append(&ledger, 3);
    let proof = dir.path().join("later.ots");
    fs::write(&proof, crafted_ots_proof(&statement_hash(&ledger, 5), None)).unwrap();
    assert!(run(&[
        "ledger",
        "anchor",
        s(&ledger),
        "--method",
        "ots",
        "--proof",
        s(&proof)
    ])
    .status
    .success());

    let out = run(&[
        "ledger",
        "verify",
        s(&ledger),
        "--ca-file",
        s(&tsa.ca_file()),
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("after seq 2, the latest anchor"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn an_untrusted_option_needs_a_ca_file() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 2);
    let out = run(&["ledger", "verify", s(&ledger), "--untrusted", "x.crt"]);
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn anchoring_does_not_change_the_ledger() {
    let dir = scratch();
    let ledger = make_ledger(dir.path(), "t.ledger.jsonl", 4);
    let before = fs::read(&ledger).unwrap();
    assert!(run(&["ledger", "anchor", s(&ledger), "--method", "tsa"])
        .status
        .success());
    assert!(anchor_tsa(&ledger, 3).status.success());
    assert!(run(&["ledger", "verify", s(&ledger)]).status.success());
    assert_eq!(fs::read(&ledger).unwrap(), before);
}
