// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ledger file: create, append, head, locking and refusals.

mod common;

use std::fs;
use std::sync::Arc;
use std::thread;

use common::{commitment, scratch, ts};
use nancy::ledger::{verify_bytes, ActorRole, CaseId, ErrorKind, EventType, Ledger, StoreError};
use serde_json::Value;

fn append(ledger: &Ledger, event: EventType, label: &str) -> nancy::ledger::Entry {
    ledger
        .append(
            CaseId::random().unwrap(),
            event,
            ActorRole::System,
            commitment(label),
        )
        .unwrap()
}

#[test]
fn init_writes_a_verifying_genesis_entry() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    let report = ledger.verify().unwrap();
    assert!(report.is_ok());
    assert_eq!(report.entries, 1);
    let head = ledger.head().unwrap();
    assert_eq!(head.seq, 0);
    let raw = fs::read(&path).unwrap();
    assert!(raw.ends_with(b"\n"));
    assert!(String::from_utf8(raw)
        .unwrap()
        .contains("\"event_type\":\"ledger_initialised\""));
}

#[cfg(unix)]
#[test]
fn the_ledger_file_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    Ledger::init(&path).unwrap();
    let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode & 0o077, 0, "group and other have access: {mode:o}");
}

#[test]
fn init_refuses_to_overwrite_an_existing_file() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    Ledger::init(&path).unwrap();
    append(&Ledger::open(&path), EventType::Reported, "x");
    let before = fs::read(&path).unwrap();
    assert!(matches!(Ledger::init(&path), Err(StoreError::Io { .. })));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn init_refuses_to_replace_a_file_that_is_not_a_ledger() {
    let dir = scratch();
    let path = dir.path().join("notes.txt");
    fs::write(&path, b"unrelated").unwrap();
    assert!(Ledger::init(&path).is_err());
    assert_eq!(fs::read(&path).unwrap(), b"unrelated");
}

#[test]
fn appended_entries_chain_and_the_head_follows() {
    let dir = scratch();
    let ledger = Ledger::init(dir.path().join("a.ledger.jsonl")).unwrap();
    let genesis = ledger.head().unwrap();
    let first = append(&ledger, EventType::Reported, "one");
    let second = append(&ledger, EventType::Triaged, "two");
    assert_eq!((first.seq, second.seq), (1, 2));
    assert_eq!(first.prev_hash, genesis.entry_hash);
    assert_eq!(second.prev_hash, first.entry_hash);
    let head = ledger.head().unwrap();
    assert_eq!((head.seq, head.entry_hash), (2, second.entry_hash));
    assert!(ledger.verify().unwrap().is_ok());
}

#[test]
fn every_stored_line_is_exactly_the_canonical_entry_plus_newline() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    append(&ledger, EventType::Reported, "one");
    append(&ledger, EventType::Promoted, "two");
    let raw = fs::read(&path).unwrap();
    for line in raw.split_inclusive(|&b| b == b'\n') {
        let value: Value = serde_json::from_slice(&line[..line.len() - 1]).unwrap();
        let mut again = nancy::ledger::canonical::canonical(&value).unwrap();
        again.push(b'\n');
        assert_eq!(again, line);
    }
}

#[test]
fn an_entry_holds_only_the_nine_fixed_fields() {
    // Red lines 2 and 3: nothing but commitments and metadata can be stored.
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    append(&ledger, EventType::Reported, "one");
    for line in fs::read_to_string(&path).unwrap().lines() {
        let value: Value = serde_json::from_str(line).unwrap();
        let mut keys: Vec<&str> = value
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "actor_role",
                "case_id",
                "entry_hash",
                "event_type",
                "payload_commitment",
                "prev_hash",
                "seq",
                "ts",
                "v"
            ]
        );
    }
}

#[test]
fn the_genesis_event_cannot_be_appended() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    let before = fs::read(&path).unwrap();
    let result = ledger.append(
        CaseId::random().unwrap(),
        EventType::LedgerInitialised,
        ActorRole::System,
        commitment("x"),
    );
    assert!(matches!(result, Err(StoreError::Entry(_))));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn append_refuses_when_the_last_entry_has_been_tampered_with() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    append(&ledger, EventType::Reported, "one");
    append(&ledger, EventType::Triaged, "two");

    let mut raw = fs::read(&path).unwrap();
    let position = raw.len() - 40; // inside the last entry
    raw[position] ^= 0x01;
    fs::write(&path, &raw).unwrap();

    let result = ledger.append(
        CaseId::random().unwrap(),
        EventType::Promoted,
        ActorRole::Lawyer,
        commitment("three"),
    );
    match result {
        Err(StoreError::Invalid(err)) => assert_eq!(err.seq, 2),
        other => panic!("expected a refusal, got {other:?}"),
    }
    assert_eq!(
        fs::read(&path).unwrap(),
        raw,
        "a refused append must not change the file"
    );
}

#[test]
fn append_refuses_when_an_earlier_entry_has_been_tampered_with() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    for label in ["a", "b", "c"] {
        append(&ledger, EventType::Reported, label);
    }
    let mut raw = fs::read(&path).unwrap();
    let first_line_end = raw.iter().position(|&b| b == b'\n').unwrap();
    raw[first_line_end + 30] ^= 0x01; // inside entry 1
    fs::write(&path, &raw).unwrap();
    assert!(matches!(
        ledger.append(
            CaseId::random().unwrap(),
            EventType::Closed,
            ActorRole::System,
            commitment("z")
        ),
        Err(StoreError::Invalid(_))
    ));
}

#[test]
fn head_refuses_a_ledger_that_does_not_verify() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    append(&ledger, EventType::Reported, "one");
    let mut raw = fs::read(&path).unwrap();
    let position = raw.len() - 5;
    raw[position] ^= 0x01;
    fs::write(&path, raw).unwrap();
    assert!(matches!(ledger.head(), Err(StoreError::Invalid(_))));
}

#[test]
fn append_refuses_a_clock_that_runs_behind_the_last_entry() {
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    let ledger = Ledger::init_at(&path, ts(1_000)).unwrap();
    let before = fs::read(&path).unwrap();
    let result = ledger.append_at(
        ts(999),
        CaseId::random().unwrap(),
        EventType::Reported,
        ActorRole::System,
        commitment("x"),
    );
    assert!(matches!(result, Err(StoreError::ClockBehind { .. })));
    assert_eq!(fs::read(&path).unwrap(), before);
    // Same second is fine.
    ledger
        .append_at(
            ts(1_000),
            CaseId::random().unwrap(),
            EventType::Reported,
            ActorRole::System,
            commitment("x"),
        )
        .unwrap();
    assert!(ledger.verify().unwrap().is_ok());
}

#[test]
fn append_to_a_missing_file_fails_without_creating_it() {
    let dir = scratch();
    let path = dir.path().join("missing.jsonl");
    let result = Ledger::open(&path).append(
        CaseId::random().unwrap(),
        EventType::Reported,
        ActorRole::System,
        commitment("x"),
    );
    assert!(matches!(result, Err(StoreError::Io { .. })));
    assert!(!path.exists());
}

#[test]
fn append_to_an_empty_file_is_refused() {
    let dir = scratch();
    let path = dir.path().join("empty.jsonl");
    fs::write(&path, b"").unwrap();
    match Ledger::open(&path).append(
        CaseId::random().unwrap(),
        EventType::Reported,
        ActorRole::System,
        commitment("x"),
    ) {
        Err(StoreError::Invalid(err)) => assert_eq!(err.kind, ErrorKind::Empty),
        other => panic!("{other:?}"),
    }
}

#[test]
fn verifying_a_missing_file_is_an_error_not_a_pass() {
    let dir = scratch();
    assert!(matches!(
        Ledger::open(dir.path().join("nope.jsonl")).verify(),
        Err(StoreError::Io { .. })
    ));
}

/// "Concurrent appends from two processes do not corrupt the file" (threads here; the process
/// version is in ledger_cli.rs). Each thread opens its own file handle, so the file lock, not
/// luck, is what keeps the chain intact.
#[test]
fn concurrent_appends_from_threads_keep_the_chain_intact() {
    const THREADS: usize = 8;
    const PER_THREAD: usize = 25;
    let dir = scratch();
    let path = dir.path().join("a.ledger.jsonl");
    Ledger::init(&path).unwrap();
    let path = Arc::new(path);

    let handles: Vec<_> = (0..THREADS)
        .map(|t| {
            let path = Arc::clone(&path);
            thread::spawn(move || {
                let ledger = Ledger::open(path.as_path());
                for n in 0..PER_THREAD {
                    ledger
                        .append(
                            CaseId::random().unwrap(),
                            EventType::Triaged,
                            ActorRole::System,
                            commitment(&format!("{t}-{n}")),
                        )
                        .unwrap();
                }
            })
        })
        .collect();
    for handle in handles {
        handle.join().unwrap();
    }

    let report = verify_bytes(&fs::read(path.as_path()).unwrap());
    assert!(report.is_ok(), "{:?}", report.error);
    assert_eq!(report.entries as usize, 1 + THREADS * PER_THREAD);
}

// ---- Patch 07 hooks: `append_committing` and `entries` ----

#[test]
fn append_committing_hands_over_the_seq_the_entry_will_get() {
    let dir = scratch();
    let ledger = Ledger::init(dir.path().join("c.ledger.jsonl")).unwrap();
    append(&ledger, EventType::Reported, "first");
    let mut seen = None;
    let entry = ledger
        .append_committing(
            CaseId::random().unwrap(),
            EventType::Promoted,
            ActorRole::Custodian,
            |seq| {
                seen = Some(seq);
                Ok::<_, std::convert::Infallible>(commitment("made after the seq was known"))
            },
        )
        .unwrap();
    assert_eq!(seen, Some(2));
    assert_eq!(entry.seq, 2);
    assert_eq!(
        entry.payload_commitment,
        commitment("made after the seq was known")
    );
    assert!(ledger.verify().unwrap().is_ok());
}

#[test]
fn append_committing_appends_nothing_when_the_closure_fails() {
    let dir = scratch();
    let path = dir.path().join("c.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    let before = fs::read(&path).unwrap();
    let result = ledger.append_committing(
        CaseId::random().unwrap(),
        EventType::Promoted,
        ActorRole::Custodian,
        |_| Err::<nancy::ledger::Hex32, _>("the caller's step failed"),
    );
    assert!(matches!(
        result,
        Err(nancy::ledger::CommitError::Commit(
            "the caller's step failed"
        ))
    ));
    assert_eq!(fs::read(&path).unwrap(), before);
}

#[test]
fn append_committing_does_not_run_the_closure_on_a_broken_ledger() {
    let dir = scratch();
    let path = dir.path().join("c.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    fs::write(&path, b"not a ledger\n").unwrap();
    let mut ran = false;
    let result = ledger.append_committing(
        CaseId::random().unwrap(),
        EventType::Promoted,
        ActorRole::Custodian,
        |_| {
            ran = true;
            Ok::<_, std::convert::Infallible>(commitment("x"))
        },
    );
    assert!(matches!(result, Err(nancy::ledger::CommitError::Store(_))));
    assert!(
        !ran,
        "the closure ran against a ledger that does not verify"
    );
}

#[test]
fn append_committing_refuses_the_genesis_event_without_running_the_closure() {
    let dir = scratch();
    let ledger = Ledger::init(dir.path().join("c.ledger.jsonl")).unwrap();
    let mut ran = false;
    let result = ledger.append_committing(
        CaseId::random().unwrap(),
        EventType::LedgerInitialised,
        ActorRole::System,
        |_| {
            ran = true;
            Ok::<_, std::convert::Infallible>(commitment("x"))
        },
    );
    assert!(result.is_err());
    assert!(!ran);
}

#[test]
fn concurrent_committing_appends_each_see_a_distinct_seq() {
    let dir = scratch();
    let ledger = Arc::new(Ledger::init(dir.path().join("c.ledger.jsonl")).unwrap());
    let handles: Vec<_> = (0..8)
        .map(|_| {
            let ledger = Arc::clone(&ledger);
            thread::spawn(move || {
                let mut seen = 0;
                let entry = ledger
                    .append_committing(
                        CaseId::random().unwrap(),
                        EventType::Promoted,
                        ActorRole::Custodian,
                        |seq| {
                            seen = seq;
                            Ok::<_, std::convert::Infallible>(commitment(&format!("c{seq}")))
                        },
                    )
                    .unwrap();
                assert_eq!(
                    seen, entry.seq,
                    "the seq handed over is not the seq written"
                );
                entry.seq
            })
        })
        .collect();
    let mut seqs: Vec<u64> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=8).collect::<Vec<_>>());
    assert!(ledger.verify().unwrap().is_ok());
}

#[test]
fn entries_returns_every_entry_in_order_and_refuses_a_broken_ledger() {
    let dir = scratch();
    let path = dir.path().join("e.ledger.jsonl");
    let ledger = Ledger::init(&path).unwrap();
    let a = append(&ledger, EventType::Reported, "a");
    let b = append(&ledger, EventType::Triaged, "b");
    let entries = ledger.entries().unwrap();
    assert_eq!(entries.len(), 3);
    assert_eq!(entries[0].event_type, EventType::LedgerInitialised);
    assert_eq!(entries[1], a);
    assert_eq!(entries[2], b);
    assert_eq!(
        entries.last().unwrap().entry_hash,
        ledger.head().unwrap().entry_hash
    );

    let mut raw = fs::read(&path).unwrap();
    let middle = raw.len() / 2;
    raw[middle] ^= 1;
    fs::write(&path, raw).unwrap();
    assert!(ledger.entries().is_err());
}
