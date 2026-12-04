// SPDX-License-Identifier: AGPL-3.0-or-later
//! The case lifecycle as a state machine (Patch 12, ADR-0008).
//!
//! [`State`] is an enum, and [`next`] is the **one** function that decides whether a step is
//! allowed. Everything that records, replays or checks a case goes through it, so an illegal move
//! is refused in one place and nowhere else needs its own copy of the rules.
//!
//! The table in [`State::allowed_next`] is the draft agreed in ADR-0008. It is meant to be changed
//! when Kamanau changes the lifecycle: edit that one `match`, and the tests (which list every
//! allowed pair separately) tell you exactly which pairs moved.

use std::fmt;

use super::intake::IntakeStatus;
use crate::ledger::EventType;

/// Where a case stands. One state per lifecycle event type of the ledger (ADR-0003).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum State {
    /// The case is registered in Nancy (a report exists in the intake tool).
    Reported,
    /// A recipient has judged the report in scope.
    Triaged,
    /// A de-identified record was promoted (Patch 13). Not visible in the intake tool, on purpose.
    Promoted,
    /// Lawyers chose a route: a request to the company, a complaint to an authority, a court action.
    LegalRouteChosen,
    /// A request, complaint or filing was sent. External: a human sent it.
    RequestSent,
    /// The company or an authority replied. External.
    ResponseReceived,
    /// A court or authority ordered a remedy. External.
    OrderIssued,
    /// The company stated what it did to comply. External. Never a verification (red line 7).
    AttestationReceived,
    /// A lawful check of an attestation was run. External. Its outcome is in the challenge record.
    ChallengeRun,
    /// Nancy stopped tracking the case. A tracking decision, not a legal outcome. Final.
    Closed,
}

impl State {
    /// Every state, in the order a case usually meets them.
    pub const ALL: [State; 10] = [
        State::Reported,
        State::Triaged,
        State::Promoted,
        State::LegalRouteChosen,
        State::RequestSent,
        State::ResponseReceived,
        State::OrderIssued,
        State::AttestationReceived,
        State::ChallengeRun,
        State::Closed,
    ];

    /// The ledger event that moves a case into this state.
    pub fn event(self) -> EventType {
        match self {
            State::Reported => EventType::Reported,
            State::Triaged => EventType::Triaged,
            State::Promoted => EventType::Promoted,
            State::LegalRouteChosen => EventType::LegalRouteChosen,
            State::RequestSent => EventType::RequestSent,
            State::ResponseReceived => EventType::ResponseReceived,
            State::OrderIssued => EventType::OrderIssued,
            State::AttestationReceived => EventType::AttestationReceived,
            State::ChallengeRun => EventType::ChallengeRun,
            State::Closed => EventType::Closed,
        }
    }

    /// The state a ledger event moves a case into. `None` for the two events that are not steps of
    /// a case's lifecycle: the genesis entry, and `record_shredded` (which concerns one stored
    /// record, can happen in any state and never changes the state).
    pub fn from_event(event: EventType) -> Option<State> {
        match event {
            EventType::LedgerInitialised
            | EventType::RecordShredded
            | EventType::ExportApproved => None,
            EventType::Reported => Some(State::Reported),
            EventType::Triaged => Some(State::Triaged),
            EventType::Promoted => Some(State::Promoted),
            EventType::LegalRouteChosen => Some(State::LegalRouteChosen),
            EventType::RequestSent => Some(State::RequestSent),
            EventType::ResponseReceived => Some(State::ResponseReceived),
            EventType::OrderIssued => Some(State::OrderIssued),
            EventType::AttestationReceived => Some(State::AttestationReceived),
            EventType::ChallengeRun => Some(State::ChallengeRun),
            EventType::Closed => Some(State::Closed),
        }
    }

    /// The state's name: the same snake_case text as its ledger event.
    pub fn name(self) -> &'static str {
        self.event().as_str()
    }

    /// No step may follow a closed case. A new matter gets a new case id.
    pub fn is_terminal(self) -> bool {
        self == State::Closed
    }

    /// The states a case may move to from this one. **This is the lifecycle.**
    ///
    /// A step that really repeats in the world (a follow-up request, a second reply, an appeal
    /// court's order, a revised attestation, a second check) is allowed to repeat. Everything else
    /// is refused. `Closed` has no exits.
    pub fn allowed_next(self) -> &'static [State] {
        use State::*;
        match self {
            Reported => &[Triaged, Closed],
            Triaged => &[Promoted, LegalRouteChosen, Closed],
            Promoted => &[LegalRouteChosen, Closed],
            LegalRouteChosen => &[RequestSent, Closed],
            RequestSent => &[
                RequestSent,
                ResponseReceived,
                OrderIssued,
                AttestationReceived,
                Closed,
            ],
            ResponseReceived => &[
                ResponseReceived,
                RequestSent,
                OrderIssued,
                AttestationReceived,
                Closed,
            ],
            OrderIssued => &[OrderIssued, AttestationReceived, RequestSent, Closed],
            AttestationReceived => &[AttestationReceived, ChallengeRun, Closed],
            ChallengeRun => &[ChallengeRun, AttestationReceived, RequestSent, Closed],
            Closed => &[],
        }
    }

    /// The taxonomy `remedy_status` term this state corresponds to, where there is exactly one
    /// (Patch 12: "status names come from the taxonomy's `remedy_status` where possible").
    ///
    /// * The four states before any request is sent are all `none_sought`.
    /// * `ChallengeRun` has none: the taxonomy splits it into `challenge_passed` and
    ///   `challenge_failed`, and the ledger event does not say which. The outcome is in the
    ///   challenge record (Patch 08).
    /// * `no_response` and `litigation_filed` have no event of their own either: the first is a
    ///   deadline passing (the Patch 08 clock), the second is a kind of `request_sent` (see
    ///   ADR-0008, "Open points").
    pub fn remedy_status(self) -> Option<&'static str> {
        match self {
            State::Reported | State::Triaged | State::Promoted | State::LegalRouteChosen => {
                Some("none_sought")
            }
            State::RequestSent => Some("request_sent"),
            State::ResponseReceived => Some("response_received"),
            State::OrderIssued => Some("order_issued"),
            State::AttestationReceived => Some("attestation_received"),
            State::ChallengeRun => None,
            State::Closed => Some("closed"),
        }
    }

    /// Which intake-tool (GlobaLeaks) status a report in this state is expected to show.
    ///
    /// The intake tool has statuses for the internal steps only. Once a request has been sent the
    /// report stays at `RequestSent` there until the case closes, because the intake tool has
    /// nowhere to record what happens outside it. `Promoted` is deliberately invisible there: a
    /// status change for it would put a second timestamp next to the ledger's (threat I3).
    pub fn intake_status(self) -> IntakeStatus {
        match self {
            State::Reported => IntakeStatus::Reported,
            State::Triaged | State::Promoted => IntakeStatus::Triaged,
            State::LegalRouteChosen => IntakeStatus::LegalRouteChosen,
            State::RequestSent
            | State::ResponseReceived
            | State::OrderIssued
            | State::AttestationReceived
            | State::ChallengeRun => IntakeStatus::RequestSent,
            State::Closed => IntakeStatus::Closed,
        }
    }

    /// `true` for the steps that happen outside the intake tool and are recorded only in the
    /// ledger: nothing in the intake tool can show them.
    pub fn is_external(self) -> bool {
        matches!(
            self,
            State::ResponseReceived
                | State::OrderIssued
                | State::AttestationReceived
                | State::ChallengeRun
        )
    }
}

impl fmt::Display for State {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Why a step was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransitionError {
    /// The event is the genesis entry, `record_shredded` or `export_approved`. None is a
    /// lifecycle step.
    NotALifecycleEvent(EventType),
    /// A case with no history can only begin with `reported`.
    MustStartWithReported { attempted: State },
    /// The case is closed, and nothing follows a closed case.
    CaseClosed { attempted: State },
    /// The step is not in the table for the current state.
    Illegal { from: State, to: State },
}

impl fmt::Display for TransitionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TransitionError::NotALifecycleEvent(event) => write!(
                f,
                "{event} is not a step of a case's lifecycle (the genesis entry, record_shredded and export_approved are not)"
            ),
            TransitionError::MustStartWithReported { attempted } => write!(
                f,
                "a case that has no history can only begin with `reported`, not `{attempted}`"
            ),
            TransitionError::CaseClosed { attempted } => write!(
                f,
                "the case is closed and nothing can follow it, so `{attempted}` is refused \
                 (a new matter gets a new case id)"
            ),
            TransitionError::Illegal { from, to } => {
                let allowed: Vec<&str> = from.allowed_next().iter().map(|s| s.name()).collect();
                write!(
                    f,
                    "a case that is `{from}` cannot move to `{to}`; from `{from}` the allowed steps are: {}",
                    allowed.join(", ")
                )
            }
        }
    }
}

impl std::error::Error for TransitionError {}

/// The single choke point: the state a case reaches when `event` happens to a case that is in
/// `current` (`None` for a case with no history), or the reason it may not.
pub fn next(current: Option<State>, event: EventType) -> Result<State, TransitionError> {
    let to = State::from_event(event).ok_or(TransitionError::NotALifecycleEvent(event))?;
    match current {
        None if to == State::Reported => Ok(to),
        None => Err(TransitionError::MustStartWithReported { attempted: to }),
        Some(from) if from.is_terminal() => Err(TransitionError::CaseClosed { attempted: to }),
        Some(from) if from.allowed_next().contains(&to) => Ok(to),
        Some(from) => Err(TransitionError::Illegal { from, to }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every allowed step, written out separately from the `match` in `allowed_next`, so that a
    /// change to either one without the other fails a test.
    const ALLOWED: &[(&str, &str)] = &[
        ("reported", "triaged"),
        ("reported", "closed"),
        ("triaged", "promoted"),
        ("triaged", "legal_route_chosen"),
        ("triaged", "closed"),
        ("promoted", "legal_route_chosen"),
        ("promoted", "closed"),
        ("legal_route_chosen", "request_sent"),
        ("legal_route_chosen", "closed"),
        ("request_sent", "request_sent"),
        ("request_sent", "response_received"),
        ("request_sent", "order_issued"),
        ("request_sent", "attestation_received"),
        ("request_sent", "closed"),
        ("response_received", "response_received"),
        ("response_received", "request_sent"),
        ("response_received", "order_issued"),
        ("response_received", "attestation_received"),
        ("response_received", "closed"),
        ("order_issued", "order_issued"),
        ("order_issued", "attestation_received"),
        ("order_issued", "request_sent"),
        ("order_issued", "closed"),
        ("attestation_received", "attestation_received"),
        ("attestation_received", "challenge_run"),
        ("attestation_received", "closed"),
        ("challenge_run", "challenge_run"),
        ("challenge_run", "attestation_received"),
        ("challenge_run", "request_sent"),
        ("challenge_run", "closed"),
    ];

    fn event(name: &str) -> EventType {
        name.parse().unwrap()
    }

    #[test]
    fn every_pair_is_decided_exactly_as_the_written_table_says() {
        let mut allowed = 0;
        for from in State::ALL {
            for to in State::ALL {
                let want = ALLOWED.contains(&(from.name(), to.name()));
                let got = next(Some(from), to.event());
                assert_eq!(got.is_ok(), want, "{from} -> {to}: {got:?}");
                if want {
                    assert_eq!(got, Ok(to));
                    allowed += 1;
                }
            }
        }
        assert_eq!(
            allowed,
            ALLOWED.len(),
            "the table lists a pair twice or a state that does not exist"
        );
    }

    #[test]
    fn a_new_case_can_only_begin_with_reported() {
        assert_eq!(next(None, EventType::Reported), Ok(State::Reported));
        for state in State::ALL.into_iter().filter(|s| *s != State::Reported) {
            assert_eq!(
                next(None, state.event()),
                Err(TransitionError::MustStartWithReported { attempted: state }),
                "{state}"
            );
        }
    }

    #[test]
    fn reported_cannot_repeat() {
        assert_eq!(
            next(Some(State::Reported), EventType::Reported),
            Err(TransitionError::Illegal {
                from: State::Reported,
                to: State::Reported
            })
        );
    }

    #[test]
    fn nothing_follows_closed() {
        assert!(State::Closed.is_terminal());
        assert!(State::Closed.allowed_next().is_empty());
        for to in State::ALL {
            assert_eq!(
                next(Some(State::Closed), to.event()),
                Err(TransitionError::CaseClosed { attempted: to })
            );
        }
    }

    #[test]
    fn steps_that_skip_the_route_or_the_order_are_refused() {
        for (from, to) in [
            ("reported", "order_issued"),
            ("reported", "request_sent"),
            ("triaged", "request_sent"),
            ("triaged", "attestation_received"),
            ("promoted", "request_sent"),
            ("legal_route_chosen", "order_issued"),
            ("legal_route_chosen", "attestation_received"),
            ("request_sent", "challenge_run"),
            ("response_received", "challenge_run"),
            ("order_issued", "challenge_run"),
            ("attestation_received", "request_sent"),
            ("attestation_received", "order_issued"),
            ("challenge_run", "order_issued"),
            ("order_issued", "triaged"),
            ("request_sent", "reported"),
            ("request_sent", "legal_route_chosen"),
        ] {
            let from_state = State::from_event(event(from)).unwrap();
            assert_eq!(
                next(Some(from_state), event(to)),
                Err(TransitionError::Illegal {
                    from: from_state,
                    to: State::from_event(event(to)).unwrap()
                }),
                "{from} -> {to} must be refused"
            );
        }
    }

    #[test]
    fn the_genesis_entry_and_record_shredded_are_not_steps() {
        for event in [
            EventType::LedgerInitialised,
            EventType::RecordShredded,
            EventType::ExportApproved,
        ] {
            for current in [None, Some(State::Triaged), Some(State::Closed)] {
                assert_eq!(
                    next(current, event),
                    Err(TransitionError::NotALifecycleEvent(event))
                );
            }
        }
    }

    #[test]
    fn states_and_events_match_one_to_one() {
        for state in State::ALL {
            assert_eq!(State::from_event(state.event()), Some(state));
            assert_eq!(state.name(), state.event().as_str());
        }
        let steps = EventType::ALL
            .into_iter()
            .filter(|event| State::from_event(*event).is_some())
            .count();
        assert_eq!(steps, State::ALL.len());
    }

    #[test]
    fn every_state_can_still_reach_closed_and_every_state_is_reachable() {
        // Reachability from the start, following the table.
        let mut seen = vec![State::Reported];
        let mut frontier = vec![State::Reported];
        while let Some(state) = frontier.pop() {
            for &to in state.allowed_next() {
                if !seen.contains(&to) {
                    seen.push(to);
                    frontier.push(to);
                }
            }
        }
        assert_eq!(seen.len(), State::ALL.len(), "unreachable states exist");
        // No dead ends: each state reaches `Closed`.
        for start in State::ALL {
            let mut seen = vec![start];
            let mut frontier = vec![start];
            while let Some(state) = frontier.pop() {
                for &to in state.allowed_next() {
                    if !seen.contains(&to) {
                        seen.push(to);
                        frontier.push(to);
                    }
                }
            }
            assert!(seen.contains(&State::Closed), "{start} cannot reach closed");
        }
    }

    #[test]
    fn the_external_steps_have_no_intake_status_of_their_own() {
        for state in State::ALL.into_iter().filter(|s| s.is_external()) {
            assert_eq!(state.intake_status(), IntakeStatus::RequestSent, "{state}");
        }
        assert_eq!(State::Promoted.intake_status(), IntakeStatus::Triaged);
    }

    #[test]
    fn error_messages_name_the_rule_and_say_what_is_allowed() {
        let text = next(Some(State::Triaged), EventType::OrderIssued)
            .unwrap_err()
            .to_string();
        assert!(
            text.contains("`triaged` cannot move to `order_issued`"),
            "{text}"
        );
        assert!(
            text.contains("promoted, legal_route_chosen, closed"),
            "{text}"
        );
    }
}
