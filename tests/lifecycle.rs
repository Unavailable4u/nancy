// SPDX-License-Identifier: AGPL-3.0-or-later
//! The case lifecycle through the public library API (Patch 12): every step is one ledger event
//! whose commitment covers the transition record, an illegal step writes nothing anywhere, and
//! the check and the append are one atomic action. Everything here is synthetic.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::thread;

use nancy::ledger::{ActorRole, CaseId, EventType, Ledger};
use nancy::lifecycle::{record_transition, replay, LifecycleError, State, TransitionError};
use nancy::shred::{read_payload, shred_record, Kek, KeyStore, PayloadStore};
use serde_json::json;

struct Rig {
    dir: tempfile::TempDir,
    ledger: Ledger,
    keys: KeyStore,
    payloads: PayloadStore,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::init(dir.path().join("t.ledger.jsonl")).unwrap();
        let keys = KeyStore::create(dir.path().join("keys"), Kek::generate().unwrap()).unwrap();
        let payloads = PayloadStore::create(dir.path().join("payloads")).unwrap();
        Rig {
            dir,
            ledger,
            keys,
            payloads,
        }
    }

    fn step(
        &self,
        case: CaseId,
        event: EventType,
    ) -> Result<nancy::lifecycle::Recorded, LifecycleError> {
        record_transition(
            &self.ledger,
            &self.keys,
            &self.payloads,
            case,
            event,
            ActorRole::Custodian,
        )
    }

    fn state(&self, case: CaseId) -> Option<State> {
        replay(&self.ledger.entries().unwrap()).state_of(case)
    }

    /// Everything on disk that a step could touch: the ledger, the key store, the payload store.
    fn snapshot(&self) -> Vec<(String, Vec<u8>)> {
        let mut files = Vec::new();
        collect(self.dir.path(), self.dir.path(), &mut files);
        files.sort();
        files
    }
}

fn collect(root: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
    for item in fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.is_dir() {
            collect(root, &path, out);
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

/// The longest legal path of plain steps: every state of the lifecycle except `promoted`, with the
/// repeats that happen in the world. `promoted` is written only by the promotion gate (Patch 13),
/// which has its own tests in `tests/promotion.rs`; a plain transition refuses it.
const FULL_PATH: &[EventType] = &[
    EventType::Reported,
    EventType::Triaged,
    EventType::LegalRouteChosen,
    EventType::RequestSent,
    EventType::ResponseReceived,
    EventType::RequestSent, // a follow-up
    EventType::OrderIssued,
    EventType::AttestationReceived,
    EventType::ChallengeRun,
    EventType::AttestationReceived, // a revised attestation
    EventType::ChallengeRun,
    EventType::Closed,
];

#[test]
fn every_step_is_one_ledger_event_and_the_commitment_covers_the_transition_record() {
    let rig = Rig::new();
    let case = CaseId::random().unwrap();
    let mut from: Option<State> = None;
    for event in FULL_PATH {
        let before = rig.ledger.entries().unwrap().len();
        let done = rig.step(case, *event).unwrap();
        let entries = rig.ledger.entries().unwrap();
        assert_eq!(entries.len(), before + 1, "exactly one entry per step");
        assert_eq!(entries.last().unwrap().event_type, *event);
        assert_eq!(done.from, from);
        assert_eq!(Some(done.to), State::from_event(*event));

        // The sealed payload is the transition record, and it matches the ledger's commitment.
        let payload = read_payload(&rig.ledger, &rig.keys, &rig.payloads, &done.appended.record)
            .expect("decrypts and matches the commitment");
        let record = payload.to_value().unwrap();
        assert_eq!(record["kind"], "lifecycle_transition");
        assert_eq!(record["case_id"], case.to_string());
        assert_eq!(record["to"], event.as_str());
        assert_eq!(record["from"], json!(from.map(State::name)));
        from = Some(done.to);
    }
    assert_eq!(rig.state(case), Some(State::Closed));
    assert!(replay(&rig.ledger.entries().unwrap()).violations.is_empty());
    assert!(rig.ledger.verify().unwrap().error.is_none());
}

#[test]
fn an_illegal_step_writes_nothing_anywhere() {
    let rig = Rig::new();
    let case = CaseId::random().unwrap();
    rig.step(case, EventType::Reported).unwrap();
    rig.step(case, EventType::Triaged).unwrap();
    let before = rig.snapshot();

    for event in [
        EventType::OrderIssued,
        EventType::ChallengeRun,
        EventType::RequestSent,
        EventType::Reported,
        EventType::Triaged,
    ] {
        match rig.step(case, event) {
            Err(LifecycleError::Refused(TransitionError::Illegal { from, to })) => {
                assert_eq!(from, State::Triaged);
                assert_eq!(Some(to), State::from_event(event));
            }
            other => panic!("{event}: expected an Illegal refusal, got {other:?}"),
        }
        assert_eq!(rig.snapshot(), before, "{event}: a refusal changed a file");
    }
    assert_eq!(rig.state(case), Some(State::Triaged));
}

#[test]
fn a_case_cannot_begin_anywhere_but_reported_and_nothing_follows_closed() {
    let rig = Rig::new();
    let before = rig.snapshot();
    let fresh = CaseId::random().unwrap();
    assert!(matches!(
        rig.step(fresh, EventType::Triaged),
        Err(LifecycleError::Refused(
            TransitionError::MustStartWithReported { .. }
        ))
    ));
    assert_eq!(rig.snapshot(), before);

    rig.step(fresh, EventType::Reported).unwrap();
    rig.step(fresh, EventType::Closed).unwrap();
    let closed = rig.snapshot();
    for event in [EventType::Reported, EventType::Triaged, EventType::Closed] {
        assert!(matches!(
            rig.step(fresh, event),
            Err(LifecycleError::Refused(TransitionError::CaseClosed { .. }))
        ));
    }
    assert_eq!(rig.snapshot(), closed);
}

#[test]
fn the_genesis_entry_and_record_shredded_are_refused_before_anything_is_touched() {
    let rig = Rig::new();
    let case = CaseId::random().unwrap();
    rig.step(case, EventType::Reported).unwrap();
    let before = rig.snapshot();
    for event in [EventType::LedgerInitialised, EventType::RecordShredded] {
        assert!(matches!(
            rig.step(case, event),
            Err(LifecycleError::Refused(
                TransitionError::NotALifecycleEvent(_)
            ))
        ));
    }
    assert_eq!(rig.snapshot(), before);
}

#[test]
fn cases_do_not_affect_each_other() {
    let rig = Rig::new();
    let (a, b) = (CaseId::random().unwrap(), CaseId::random().unwrap());
    rig.step(a, EventType::Reported).unwrap();
    rig.step(b, EventType::Reported).unwrap();
    rig.step(a, EventType::Closed).unwrap();
    // `a` is closed; `b` goes on.
    rig.step(b, EventType::Triaged).unwrap();
    assert_eq!(rig.state(a), Some(State::Closed));
    assert_eq!(rig.state(b), Some(State::Triaged));
}

/// The check and the append are one action under the ledger's lock: of several writers racing to
/// make the same non-repeatable step, exactly one is allowed, and the ledger never holds two.
#[test]
fn racing_writers_cannot_both_be_allowed_by_the_same_history() {
    const WRITERS: usize = 8;
    let rig = Arc::new(Rig::new());
    let case = CaseId::random().unwrap();
    rig.step(case, EventType::Reported).unwrap();

    let barrier = Arc::new(Barrier::new(WRITERS));
    let handles: Vec<_> = (0..WRITERS)
        .map(|_| {
            let rig = Arc::clone(&rig);
            let barrier = Arc::clone(&barrier);
            thread::spawn(move || {
                barrier.wait();
                rig.step(case, EventType::Triaged)
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();

    let allowed = results.iter().filter(|r| r.is_ok()).count();
    let refused = results
        .iter()
        .filter(|r| {
            matches!(
                r,
                Err(LifecycleError::Refused(TransitionError::Illegal { .. }))
            )
        })
        .count();
    assert_eq!(allowed, 1, "{results:?}");
    assert_eq!(refused, WRITERS - 1, "{results:?}");

    let entries = rig.ledger.entries().unwrap();
    let triaged = entries
        .iter()
        .filter(|entry| entry.event_type == EventType::Triaged)
        .count();
    assert_eq!(triaged, 1);
    assert!(replay(&entries).violations.is_empty());
    // The refused writers left no ciphertext or key behind: one record per allowed step.
    let payload_files = fs::read_dir(rig.dir.path().join("payloads"))
        .unwrap()
        .count();
    let steps = entries
        .iter()
        .filter(|entry| State::from_event(entry.event_type).is_some())
        .count();
    assert_eq!(
        payload_files - 1,
        steps,
        "expected one payload file per step plus the marker"
    );
}

#[test]
fn shredding_a_transition_record_does_not_change_the_state() {
    let rig = Rig::new();
    let case = CaseId::random().unwrap();
    rig.step(case, EventType::Reported).unwrap();
    let triaged = rig.step(case, EventType::Triaged).unwrap();
    shred_record(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &triaged.appended.record,
        ActorRole::Custodian,
    )
    .unwrap();
    // The shred event is not a lifecycle step: the case is still `triaged`, and can move on.
    assert_eq!(rig.state(case), Some(State::Triaged));
    rig.step(case, EventType::LegalRouteChosen).unwrap();
    assert_eq!(rig.state(case), Some(State::LegalRouteChosen));
    assert!(replay(&rig.ledger.entries().unwrap()).violations.is_empty());
}

#[test]
fn a_ledger_written_with_the_low_level_tool_is_replayed_without_trusting_it() {
    let rig = Rig::new();
    let case = CaseId::random().unwrap();
    rig.step(case, EventType::Reported).unwrap();
    // `Ledger::append` knows the format, not the lifecycle.
    rig.ledger
        .append(
            case,
            EventType::OrderIssued,
            ActorRole::Custodian,
            "0000000000000000000000000000000000000000000000000000000000000000"
                .parse()
                .unwrap(),
        )
        .unwrap();
    rig.step(case, EventType::Triaged).unwrap(); // still legal from `reported`
    let replayed = replay(&rig.ledger.entries().unwrap());
    assert_eq!(replayed.violations.len(), 1);
    assert_eq!(replayed.state_of(case), Some(State::Triaged));
}

/// Patch 12: "Status names come from the taxonomy's `remedy_status` where possible." Every name
/// the code uses must be a term the taxonomy has, so a renamed term cannot go unnoticed.
#[test]
fn every_remedy_status_the_lifecycle_names_is_a_taxonomy_term() {
    let text = fs::read_to_string("taxonomy/v0/axes/remedy_status.yaml").unwrap();
    let axis = nancy::taxonomy::loader::parse_axis(&text).unwrap();
    let terms: Vec<&str> = axis
        .terms
        .iter()
        .filter_map(|term| term.id.as_deref())
        .collect();
    let mut used = 0;
    for state in State::ALL {
        if let Some(name) = state.remedy_status() {
            assert!(
                terms.contains(&name),
                "`{name}` (for {state}) is not a remedy_status term"
            );
            used += 1;
        }
    }
    assert_eq!(
        used,
        State::ALL.len() - 1,
        "only challenge_run has no single term"
    );
    // The terms with no event of their own are named in ADR-0008 instead.
    for unmapped in [
        "no_response",
        "litigation_filed",
        "challenge_passed",
        "challenge_failed",
    ] {
        assert!(terms.contains(&unmapped), "the taxonomy lost `{unmapped}`");
        assert!(!State::ALL
            .iter()
            .any(|s| s.remedy_status() == Some(unmapped)));
    }
}

/// Red lines 9 and 10: a lifecycle entry's ledger line holds the random case id and a commitment,
/// never report content, and the stored record holds no free text.
#[test]
fn the_ledger_line_and_the_record_hold_no_free_text() {
    let rig = Rig::new();
    let case = CaseId::random().unwrap();
    let done = rig.step(case, EventType::Reported).unwrap();
    let line = fs::read_to_string(rig.ledger.path())
        .unwrap()
        .lines()
        .last()
        .unwrap()
        .to_string();
    assert!(
        !line.contains("lifecycle_transition"),
        "the payload must not be in the ledger: {line}"
    );
    let record = read_payload(&rig.ledger, &rig.keys, &rig.payloads, &done.appended.record)
        .unwrap()
        .to_value()
        .unwrap();
    for (key, value) in record.as_object().unwrap() {
        assert!(
            value.is_string() || value.is_null() || value.is_u64(),
            "`{key}` is neither a string, null nor an integer"
        );
    }
}
