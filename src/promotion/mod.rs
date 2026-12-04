// SPDX-License-Identifier: AGPL-3.0-or-later
//! The promotion gate (Patch 13, ADR-0009): the human-reviewed step that turns a confidential
//! report into a de-identified analytic record.
//!
//! Reports live in the intake tool, encrypted to human recipients. Nancy cannot read them and
//! must not try. A person reads a report and chooses taxonomy values for it; this module takes
//! those choices, runs a re-identification risk checklist over them, requires the decision about
//! each risk to be written down, and seals the result as the payload of a `promoted` ledger entry
//! with a key of its own (Patch 07).
//!
//! * [`form`]: [`Form`], what the recipient fills in. Taxonomy values and a coarse period only;
//!   there is no field that takes text. [`validate_record`] checks a record against the incident
//!   schema.
//! * [`risk`]: the checklist. [`Flag`], [`Severity`] (the table of what each flag demands), and
//!   the uniqueness check against the records already promoted.
//! * [`gate`]: [`Gate::promote`], [`Gate::check`] (a dry run) and [`Gate::audit`].
//!
//! Fixed decisions of the patch: no automatic export, no scheduled job, no pull of reports from
//! the intake tool (Patch 01 found no scripted access for recipients; a script would have to hold a
//! recipient's credentials). The gate is a manual form on a local machine. A person decides, and
//! `system` is refused as that person.
//!
//! **What this does not do.** It cannot tell that two different people were involved: roles are
//! labels (ADR-0003). It cannot tell whether the recipient's answers are true. The threshold *k*
//! and the list of quasi-identifiers are placeholders until Patch 18 sets them with Kamanau. It
//! does not make a small dataset anonymous; while few records exist every record is rare, and
//! nothing is publishable at first (`docs/security/data-protection-design.md`, SC-3).

pub mod form;
pub mod gate;
pub mod risk;

pub use form::{
    allowed_values, is_period, template, validate_record, Checklist, Decision, Form, FormError,
    FormIssue, Second, CHECKLIST_FIELDS, NO_SECOND_PERSON,
};
pub use gate::{
    check_decision, AuditProblem, AuditReport, DecisionIssue, DecisionNote, Evaluation, Gate,
    GateRecords, Problem, Promoted, PromotionError, PAYLOAD_KIND, PAYLOAD_VERSION,
};
pub use risk::{
    assess, derived_flags, Assessment, Combination, Flag, Severity, K_PLACEHOLDER,
    QUASI_IDENTIFIERS,
};
