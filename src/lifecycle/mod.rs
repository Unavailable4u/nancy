// SPDX-License-Identifier: AGPL-3.0-or-later
//! The case lifecycle (Patch 12, ADR-0008): a state machine, a ledger event for every step, and a
//! report on how far the intake tool has drifted from the ledger.
//!
//! Internal steps (reported, triaged, legal route chosen, request sent, closed) are also shown as
//! statuses in the intake tool, GlobaLeaks. External steps (a response, an order, an attestation, a
//! challenge) exist only in the ledger: the intake tool cannot see them, and the ledger is the
//! source of truth for everything it records. Where both sides hold a step, the drift report is
//! the reconciliation rule.
//!
//! * [`state`]: [`State`] and [`next`], the one place that decides whether a step is allowed.
//! * [`record`]: [`record_transition`] (write a step, atomically checked) and [`replay`] (read
//!   the states back out of a ledger, reporting entries that broke the rules).
//! * [`intake`]: the GlobaLeaks status configuration and the counts-only status export.
//! * [`drift`]: [`drift_report`], ledger against export.
//!
//! No part of this module handles report content, a report id, a receipt or a user: the
//! commitment of a lifecycle entry covers the transition record only, and the status export has
//! no field that could hold an identifier (red lines 3, 9 and 10).

pub mod drift;
pub mod intake;
pub mod record;
pub mod state;

pub use drift::{drift_report, DriftReport, Row};
pub use intake::{Export, ExportError, IntakeStatus};
pub use record::{
    record_transition, replay, replay_until, transition_record, CaseHistory, LifecycleError,
    Recorded, Replay, Violation,
};
pub use state::{next, State, TransitionError};
