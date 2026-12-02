// SPDX-License-Identifier: AGPL-3.0-or-later
//! Recording a transition, and reading cases' states back out of a ledger (Patch 12, ADR-0008).
//!
//! * [`record_transition`] is how a step is **written**: it asks [`next`] whether the step is
//!   allowed, under the ledger's lock, and appends the ledger event with the transition record
//!   as its payload. An illegal step writes nothing.
//! * [`replay`] is how states are **read**: it walks a ledger and applies [`next`] to every
//!   lifecycle entry. A ledger can hold an illegal sequence anyway (`nancy ledger append` is the
//!   low-level tool and does not know about the lifecycle), so replay reports such entries as
//!   [`Violation`]s instead of trusting them.
//!
//! The commitment of a lifecycle entry covers the **transition record** only: the step, the
//! state before it, and the taxonomy status. It never covers any report content (Patch 12 step 5).

use std::collections::HashMap;
use std::fmt;

use serde_json::{json, Value};

use super::state::{next, State, TransitionError};
use crate::ledger::{ActorRole, CaseId, Entry, EventType, Ledger, Timestamp};
use crate::shred::{
    append_with_payload_guarded, Appended, GuardedError, KeyStore, PayloadStore, ShredError,
};

/// The format version of the transition record, so a later change can tell old ones apart.
pub const RECORD_VERSION: u64 = 1;

/// The payload a lifecycle entry commits to. Strings and `null` only: no report content, no free
/// text, no identifier but the case's own random id.
pub fn transition_record(case_id: CaseId, from: Option<State>, to: State) -> Value {
    json!({
        "kind": "lifecycle_transition",
        "v": RECORD_VERSION,
        "case_id": case_id.to_string(),
        "from": from.map(State::name),
        "to": to.name(),
        "remedy_status": to.remedy_status(),
    })
}

/// A step that was recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recorded {
    pub appended: Appended,
    /// The state before the step; `None` for the first step of a case.
    pub from: Option<State>,
    pub to: State,
}

/// Why a step was not recorded.
#[derive(Debug)]
pub enum LifecycleError {
    /// The state machine refused the step. Nothing was stored or appended.
    Refused(TransitionError),
    /// `promoted` is not an ordinary step (Patch 13): it is written only by the promotion gate,
    /// which records the risk checklist and who approved. Nothing was stored or appended.
    PromotionNeedsGate,
    /// The step was allowed, but the ledger or a store failed.
    Shred(ShredError),
}

impl fmt::Display for LifecycleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LifecycleError::Refused(err) => err.fmt(f),
            LifecycleError::PromotionNeedsGate => write!(
                f,
                "`promoted` is not recorded as a plain step: it turns a confidential report into \
                 a de-identified record, so it goes through the promotion gate, which checks the \
                 risks and records who approved (`nancy promote add`)"
            ),
            LifecycleError::Shred(err) => err.fmt(f),
        }
    }
}

impl std::error::Error for LifecycleError {}

/// Record one step of a case: check it against the state machine, then append the ledger event
/// with the sealed transition record as its payload (Patch 07).
///
/// The check and the append happen under the ledger's exclusive lock, so two writers cannot both
/// be allowed by the same history. A refused step leaves the ledger, the key store and the payload
/// store untouched.
///
/// `role` is a label, not an authenticated identity (ADR-0003). Which role may take which step is
/// not enforced here; it is an open question for Kamanau (ADR-0008).
///
/// `promoted` is the one step this function refuses (Patch 13, [`LifecycleError::PromotionNeedsGate`]):
/// the promotion gate in [`crate::promotion`] writes it, with its own record.
pub fn record_transition(
    ledger: &Ledger,
    keystore: &KeyStore,
    payloads: &PayloadStore,
    case_id: CaseId,
    event: EventType,
    role: ActorRole,
) -> Result<Recorded, LifecycleError> {
    // Refuse the two non-steps before touching the ledger at all.
    let to = State::from_event(event).ok_or(LifecycleError::Refused(
        TransitionError::NotALifecycleEvent(event),
    ))?;
    // Red lines 4 and 17: no code path makes a promoted record without the gate's approval input.
    if to == State::Promoted {
        return Err(LifecycleError::PromotionNeedsGate);
    }
    let mut from_state: Option<State> = None;
    let appended = append_with_payload_guarded(
        ledger,
        keystore,
        payloads,
        case_id,
        event,
        role,
        |history| {
            let from = replay(history).state_of(case_id);
            next(from, event)?;
            from_state = from;
            Ok::<Value, TransitionError>(transition_record(case_id, from, to))
        },
    )
    .map_err(|err| match err {
        GuardedError::Refused(err) => LifecycleError::Refused(err),
        GuardedError::Shred(err) => LifecycleError::Shred(err),
    })?;
    Ok(Recorded {
        appended,
        from: from_state,
        to,
    })
}

/// One case, as a ledger replay sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaseHistory {
    pub case_id: CaseId,
    /// The state after the steps that were allowed. Steps that were refused are not applied.
    pub state: State,
    /// How many steps were applied.
    pub steps: u64,
    /// The `seq` of the case's first step and of its last applied step.
    pub first_seq: u64,
    pub last_seq: u64,
}

/// A ledger entry the state machine would have refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Violation {
    pub seq: u64,
    pub case_id: CaseId,
    pub error: TransitionError,
}

/// The cases of a ledger, and every entry that broke the lifecycle.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Replay {
    /// In the order each case first appears.
    pub cases: Vec<CaseHistory>,
    pub violations: Vec<Violation>,
}

impl Replay {
    /// The state of one case, `None` if it has no applied step.
    pub fn state_of(&self, case_id: CaseId) -> Option<State> {
        self.cases
            .iter()
            .find(|case| case.case_id == case_id)
            .map(|case| case.state)
    }

    /// How many cases are in each state, for every state (zero included).
    pub fn counts(&self) -> Vec<(State, usize)> {
        State::ALL
            .into_iter()
            .map(|state| {
                let count = self.cases.iter().filter(|case| case.state == state).count();
                (state, count)
            })
            .collect()
    }
}

/// Walk `entries` (a ledger that already verified) and apply the state machine to each lifecycle
/// entry. The genesis entry and `record_shredded` entries are not steps and are skipped.
///
/// An entry the machine refuses is recorded as a [`Violation`] and **not** applied, so one bad
/// entry does not rewrite what the rest of the case's history means.
pub fn replay(entries: &[Entry]) -> Replay {
    replay_until(entries, None)
}

/// [`replay`] that ignores every entry stamped after `cutoff`, to compare a ledger with something
/// read from another system at that moment. Entries are in time order, so the first later one ends
/// the walk.
pub fn replay_until(entries: &[Entry], cutoff: Option<Timestamp>) -> Replay {
    let mut replayed = Replay::default();
    let mut index_of: HashMap<CaseId, usize> = HashMap::new();
    for entry in entries {
        if cutoff.is_some_and(|cutoff| entry.ts > cutoff) {
            break;
        }
        if State::from_event(entry.event_type).is_none() {
            continue; // the genesis entry, or a record_shredded event
        }
        let slot = index_of.get(&entry.case_id).copied();
        let current = slot.map(|index| replayed.cases[index].state);
        match next(current, entry.event_type) {
            Ok(state) => match slot {
                Some(index) => {
                    let case = &mut replayed.cases[index];
                    case.state = state;
                    case.steps += 1;
                    case.last_seq = entry.seq;
                }
                None => {
                    index_of.insert(entry.case_id, replayed.cases.len());
                    replayed.cases.push(CaseHistory {
                        case_id: entry.case_id,
                        state,
                        steps: 1,
                        first_seq: entry.seq,
                        last_seq: entry.seq,
                    });
                }
            },
            Err(error) => replayed.violations.push(Violation {
                seq: entry.seq,
                case_id: entry.case_id,
                error,
            }),
        }
    }
    replayed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::Hex32;

    fn ts(offset: i64) -> Timestamp {
        Timestamp::from_unix(1_767_225_600 + offset).unwrap()
    }

    /// A chain of entries with correct hashes, built by hand for the replay tests.
    fn chain(steps: &[(CaseId, EventType)]) -> Vec<Entry> {
        let genesis = Entry::genesis(ts(0), CaseId::random().unwrap()).unwrap();
        let mut prev = genesis.entry_hash;
        let mut entries = vec![genesis];
        for (index, (case, event)) in steps.iter().enumerate() {
            let entry = Entry::new(
                index as u64 + 1,
                ts(index as i64 + 1),
                *case,
                *event,
                ActorRole::Custodian,
                Hex32::ZERO,
                prev,
            )
            .unwrap();
            prev = entry.entry_hash;
            entries.push(entry);
        }
        entries
    }

    #[test]
    fn a_record_holds_the_step_and_nothing_else() {
        let case = CaseId::random().unwrap();
        let record = transition_record(case, Some(State::Triaged), State::RequestSent);
        let object = record.as_object().unwrap();
        let mut keys: Vec<&str> = object.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["case_id", "from", "kind", "remedy_status", "to", "v"]
        );
        assert_eq!(record["from"], "triaged");
        assert_eq!(record["to"], "request_sent");
        assert_eq!(record["remedy_status"], "request_sent");
        assert_eq!(record["case_id"], case.to_string());

        let first = transition_record(case, None, State::Reported);
        assert!(first["from"].is_null());
        assert_eq!(first["remedy_status"], "none_sought");
        let challenge =
            transition_record(case, Some(State::AttestationReceived), State::ChallengeRun);
        assert!(challenge["remedy_status"].is_null());
        // Canonical JSON takes it (strings, null and integers only).
        assert!(crate::ledger::canonical::canonical(&record).is_ok());
        assert!(crate::ledger::canonical::canonical(&challenge).is_ok());
    }

    #[test]
    fn replay_follows_each_case_separately_and_skips_what_is_not_a_step() {
        let (a, b) = (CaseId::random().unwrap(), CaseId::random().unwrap());
        let entries = chain(&[
            (a, EventType::Reported),
            (b, EventType::Reported),
            (a, EventType::Triaged),
            (a, EventType::RecordShredded),
            (a, EventType::Promoted),
            (b, EventType::Triaged),
            (b, EventType::LegalRouteChosen),
        ]);
        let replayed = replay(&entries);
        assert!(replayed.violations.is_empty(), "{:?}", replayed.violations);
        assert_eq!(replayed.state_of(a), Some(State::Promoted));
        assert_eq!(replayed.state_of(b), Some(State::LegalRouteChosen));
        assert_eq!(replayed.cases.len(), 2);
        assert_eq!(replayed.cases[0].case_id, a);
        assert_eq!(replayed.cases[0].steps, 3); // the shred event is not a step
        assert_eq!(replayed.cases[0].first_seq, 1);
        assert_eq!(replayed.cases[0].last_seq, 5);
        assert_eq!(replayed.state_of(CaseId::random().unwrap()), None);
        let counts = replayed.counts();
        assert_eq!(counts.len(), State::ALL.len());
        assert!(counts.contains(&(State::Promoted, 1)));
        assert!(counts.contains(&(State::LegalRouteChosen, 1)));
        assert!(counts.contains(&(State::Closed, 0)));
    }

    #[test]
    fn an_illegal_entry_is_reported_and_not_applied() {
        let case = CaseId::random().unwrap();
        let entries = chain(&[
            (case, EventType::Reported),
            (case, EventType::OrderIssued), // skips triage, route and request
            (case, EventType::Triaged),     // still legal from `reported`
        ]);
        let replayed = replay(&entries);
        assert_eq!(replayed.violations.len(), 1);
        assert_eq!(replayed.violations[0].seq, 2);
        assert_eq!(
            replayed.violations[0].error,
            TransitionError::Illegal {
                from: State::Reported,
                to: State::OrderIssued
            }
        );
        assert_eq!(replayed.state_of(case), Some(State::Triaged));
    }

    #[test]
    fn a_case_that_does_not_begin_with_reported_is_a_violation() {
        let case = CaseId::random().unwrap();
        let replayed = replay(&chain(&[(case, EventType::Triaged)]));
        assert_eq!(replayed.cases.len(), 0);
        assert_eq!(
            replayed.violations[0].error,
            TransitionError::MustStartWithReported {
                attempted: State::Triaged
            }
        );
    }

    #[test]
    fn a_cutoff_hides_later_entries() {
        let case = CaseId::random().unwrap();
        let entries = chain(&[
            (case, EventType::Reported), // ts +1
            (case, EventType::Triaged),  // ts +2
            (case, EventType::Closed),   // ts +3
        ]);
        assert_eq!(
            replay_until(&entries, Some(ts(2))).state_of(case),
            Some(State::Triaged)
        );
        assert_eq!(replay_until(&entries, Some(ts(0))).state_of(case), None);
        assert_eq!(
            replay_until(&entries, None).state_of(case),
            Some(State::Closed)
        );
    }
}
