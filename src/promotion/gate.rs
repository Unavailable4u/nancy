// SPDX-License-Identifier: AGPL-3.0-or-later
//! The promotion gate itself (Patch 13): check, decide, seal, append, and audit.
//!
//! [`Gate::promote`] does five things inside the ledger's exclusive lock, using the history that
//! lock verified, so none of them can be undone by another writer between the check and the
//! append:
//!
//! 1. refuses `system` as the person promoting (red line 4: a named human decides);
//! 2. asks the lifecycle state machine whether the case may be promoted now (only from
//!    `triaged`, and only once);
//! 3. runs the risk checklist, including the uniqueness check against every record already
//!    promoted and not shredded;
//! 4. checks that the form's decision covers what the checklist raised: a recorded confirmation
//!    for each flagged item, a recorded override and a second approver for each blocked one;
//! 5. seals the de-identified record, with the gate's own record of what was checked and who
//!    approved, as the payload of the `promoted` ledger entry (Patch 07), and appends it.
//!
//! A refusal at any step writes nothing: not to the ledger, not to the key store, not to the
//! payload store.
//!
//! **What the record of the decision is, and is not.** The overrides, the confirmations and the
//! roles of the two people are written into the sealed record that the `promoted` entry commits
//! to. They are not separate ledger events: that would need a new event type, which is a change to
//! the ledger format (ADR-0003, and both verifiers) and has its own decision to make (ADR-0009).
//! The roles are labels, as everywhere in Nancy (ADR-0003): nothing here can show that two
//! different people were involved.

use std::collections::BTreeSet;
use std::fmt;

use serde_json::{json, Value};

use super::form::{
    validate_record, Checklist, Decision, Form, FormError, Second, CHECKLIST_FIELDS,
    NO_SECOND_PERSON,
};
use super::risk::{assess, derived_flags, Assessment, Combination, Flag, Severity, K_PLACEHOLDER};
use crate::ledger::{ActorRole, CaseId, Entry, EventType, Ledger};
use crate::lifecycle::{next, replay, transition_record, State, TransitionError};
use crate::shred::{
    append_with_payload_guarded, is_shredded, read_payload_from, Appended, GuardedError, KeyStore,
    KeyStoreError, PayloadStore, RecordId, ShredError,
};
use crate::taxonomy::build::CompiledTaxonomy;

/// The `kind` of the sealed payload of a `promoted` entry.
pub const PAYLOAD_KIND: &str = "promoted_record";

/// The format version of that payload, so a later change can tell old ones apart.
pub const PAYLOAD_VERSION: u64 = 1;

/// Something the decision in the form must still say before the record may be promoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionIssue {
    /// The form has no `decision` section at all.
    NoDecision,
    /// A blocked flag was raised and is not overridden.
    MissingOverride(Flag),
    /// A flagged item was raised and is not confirmed as checked.
    MissingAcknowledgement(Flag),
    /// A flag is listed in the decision but the checklist did not raise it.
    NotRaised(Flag),
    /// A blocked flag is only listed as acknowledged, which is not enough.
    AcknowledgementIsNotEnough(Flag),
    /// A flag that is only flagged is listed as overridden.
    OverrideNotNeeded(Flag),
    /// The form says nothing about a second approver or the exception.
    SecondApprovalNotStated,
    /// The exception was claimed, but this flag needs a real second approver.
    SecondApproverRequired(Flag),
    /// The second approver is `system`, which is not a person.
    ApproverNotHuman,
    /// The second approver has the role of the person promoting.
    ApproverSameRole(ActorRole),
}

impl fmt::Display for DecisionIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DecisionIssue::NoDecision => {
                write!(f, "the form has no `decision` section")
            }
            DecisionIssue::MissingOverride(flag) => write!(
                f,
                "`{flag}` is blocked ({}): list it in `decision.overrides`, with a second approver",
                flag.rule()
            ),
            DecisionIssue::MissingAcknowledgement(flag) => write!(
                f,
                "`{flag}` is flagged ({}): list it in `decision.acknowledged` to confirm that \
                 you checked it",
                flag.rule()
            ),
            DecisionIssue::NotRaised(flag) => write!(
                f,
                "`{flag}` is in the decision but the checklist did not raise it; list only what \
                 was raised"
            ),
            DecisionIssue::AcknowledgementIsNotEnough(flag) => write!(
                f,
                "`{flag}` is blocked, not only flagged: confirming it is not enough, it needs an \
                 override"
            ),
            DecisionIssue::OverrideNotNeeded(flag) => write!(
                f,
                "`{flag}` is only flagged, not blocked: confirm it, do not override it"
            ),
            DecisionIssue::SecondApprovalNotStated => write!(
                f,
                "`decision.second_approval` is missing: give a second approver's role, or state \
                 the exception (`{NO_SECOND_PERSON}`)"
            ),
            DecisionIssue::SecondApproverRequired(flag) => write!(
                f,
                "`{flag}` needs a real second approver: the exception is not allowed for it"
            ),
            DecisionIssue::ApproverNotHuman => write!(
                f,
                "the second approver cannot be `system`: a person in a human role must approve"
            ),
            DecisionIssue::ApproverSameRole(role) => write!(
                f,
                "the second approver has the same role as the person promoting (`{role}`); it \
                 must be a different role"
            ),
        }
    }
}

/// Why a record was not promoted, or an audit could not run.
#[derive(Debug)]
pub enum PromotionError {
    /// The form is not valid. Nothing was read from the stores.
    Form(FormError),
    /// `system` cannot promote: no automatic export, and a named human decides (red line 4).
    RoleNotAllowed(ActorRole),
    /// The lifecycle state machine does not allow `promoted` for this case now.
    Transition(TransitionError),
    /// The decision in the form does not cover the risks. Nothing was stored or appended.
    Decision(Vec<DecisionIssue>),
    /// The record was allowed, but the ledger or a store failed.
    Shred(ShredError),
    /// The operating system could not supply random bytes for the record's identifier.
    Random,
    /// A bug: the record built from a valid form did not match the incident schema.
    Internal(&'static str),
}

impl fmt::Display for PromotionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PromotionError::Form(err) => err.fmt(f),
            PromotionError::RoleNotAllowed(role) => write!(
                f,
                "`{role}` cannot promote a record: a person in a human role decides, and nothing \
                 is promoted automatically"
            ),
            PromotionError::Transition(err) => err.fmt(f),
            PromotionError::Decision(issues) => {
                write!(f, "the decision does not cover the risks:")?;
                for issue in issues {
                    write!(f, "\n  {issue}")?;
                }
                Ok(())
            }
            PromotionError::Shred(err) => err.fmt(f),
            PromotionError::Random => {
                write!(f, "the operating system could not supply random bytes")
            }
            PromotionError::Internal(what) => write!(f, "internal error: {what}"),
        }
    }
}

impl std::error::Error for PromotionError {}

impl From<ShredError> for PromotionError {
    fn from(err: ShredError) -> Self {
        PromotionError::Shred(err)
    }
}

/// What a dry run (or a promotion) found: the checklist, and what the decision still lacks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Evaluation {
    pub assessment: Assessment,
    /// The case's state before promotion.
    pub from: Option<State>,
    /// What the decision lacks. Empty means the record may be promoted.
    pub issues: Vec<DecisionIssue>,
}

/// A record that was promoted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Promoted {
    pub appended: Appended,
    pub from: Option<State>,
    pub assessment: Assessment,
}

/// What [`Gate::records`] found in the ledger.
#[derive(Debug, Clone, Default)]
pub struct GateRecords {
    /// The valid, unshredded records, in ledger order.
    pub records: Vec<Value>,
    /// Promoted entries in the ledger.
    pub promoted: usize,
    /// Of those, entries whose record was shredded.
    pub shredded: usize,
    /// Of those, entries not backed by a valid record of the gate.
    pub not_counted: usize,
}

/// The ledger and the two stores, the taxonomy the form is read against, and the threshold.
pub struct Gate<'a> {
    ledger: &'a Ledger,
    keystore: &'a KeyStore,
    payloads: &'a PayloadStore,
    taxonomy: &'a CompiledTaxonomy,
    k: u32,
}

impl<'a> Gate<'a> {
    /// A gate with the placeholder threshold [`K_PLACEHOLDER`].
    pub fn new(
        ledger: &'a Ledger,
        keystore: &'a KeyStore,
        payloads: &'a PayloadStore,
        taxonomy: &'a CompiledTaxonomy,
    ) -> Gate<'a> {
        Gate {
            ledger,
            keystore,
            payloads,
            taxonomy,
            k: K_PLACEHOLDER,
        }
    }

    /// Use another threshold. For tests and for the day Patch 18 sets the real one. Values below
    /// 2 are raised to 2, because with `k = 1` no group is ever too small and the check would
    /// silently do nothing. The command line does not offer this.
    pub fn with_k(mut self, k: u32) -> Gate<'a> {
        self.k = k.max(2);
        self
    }

    /// The threshold in use.
    pub fn k(&self) -> u32 {
        self.k
    }

    /// Everything [`Gate::promote`] would decide, without writing anything.
    pub fn check(
        &self,
        case_id: CaseId,
        role: ActorRole,
        form: &Form,
    ) -> Result<Evaluation, PromotionError> {
        let entries = self
            .ledger
            .entries()
            .map_err(|err| PromotionError::Shred(ShredError::Ledger(err)))?;
        self.evaluate(&entries, case_id, role, form)
    }

    /// Promote a record: the five steps in the module description, atomically.
    ///
    /// `role` is the role of the person promoting; it becomes the ledger entry's `actor_role` and
    /// the `proposer_role` of the sealed record. The second approver's role is in the form.
    pub fn promote(
        &self,
        case_id: CaseId,
        role: ActorRole,
        form: &Form,
    ) -> Result<Promoted, PromotionError> {
        let mut found: Option<(Assessment, Option<State>)> = None;
        let appended = append_with_payload_guarded(
            self.ledger,
            self.keystore,
            self.payloads,
            case_id,
            EventType::Promoted,
            role,
            |history| {
                let evaluation = self.evaluate(history, case_id, role, form)?;
                if !evaluation.issues.is_empty() {
                    return Err(PromotionError::Decision(evaluation.issues));
                }
                let record_id = CaseId::random().map_err(|_| PromotionError::Random)?;
                let record = form.to_record(self.taxonomy, record_id);
                if !validate_record(self.taxonomy, &record).is_empty() {
                    return Err(PromotionError::Internal(
                        "the record built from the form does not match the incident schema",
                    ));
                }
                let payload = sealed_payload(
                    case_id,
                    evaluation.from,
                    record,
                    &evaluation.assessment,
                    form,
                    role,
                )
                .ok_or(PromotionError::Internal(
                    "the decision was accepted without a second approval",
                ))?;
                found = Some((evaluation.assessment, evaluation.from));
                Ok::<Value, PromotionError>(payload)
            },
        )
        .map_err(|err| match err {
            GuardedError::Refused(err) => err,
            GuardedError::Shred(err) => PromotionError::Shred(err),
        })?;
        let (assessment, from) = found.ok_or(PromotionError::Internal(
            "a record was appended without being assessed",
        ))?;
        Ok(Promoted {
            appended,
            from,
            assessment,
        })
    }

    /// The checks of steps 1 to 4, on a ledger's verified history.
    fn evaluate(
        &self,
        history: &[Entry],
        case_id: CaseId,
        role: ActorRole,
        form: &Form,
    ) -> Result<Evaluation, PromotionError> {
        if role == ActorRole::System {
            return Err(PromotionError::RoleNotAllowed(role));
        }
        let from = replay(history).state_of(case_id);
        next(from, EventType::Promoted).map_err(PromotionError::Transition)?;
        let (earlier, unreadable) = self.earlier_records(history);
        let assessment = assess(form, &earlier, unreadable, self.k);
        let issues = check_decision(&assessment, role, form.decision.as_ref());
        Ok(Evaluation {
            assessment,
            from,
            issues,
        })
    }

    /// Walk every `promoted` entry of the ledger and say whether it is backed by a valid record
    /// from this gate. This is how a promotion written around the gate is found: with
    /// `nancy ledger append`, `nancy shred add --event promoted`, or by hand.
    ///
    /// Needs the KEK, because it opens the records. Entries whose record was shredded are
    /// counted; it is a problem if the key store still holds the key of one.
    pub fn audit(&self) -> Result<AuditReport, PromotionError> {
        let entries = self
            .ledger
            .entries()
            .map_err(|err| PromotionError::Shred(ShredError::Ledger(err)))?;
        let replayed = replay(&entries);
        let mut report = AuditReport::default();
        for entry in entries
            .iter()
            .filter(|entry| entry.event_type == EventType::Promoted)
        {
            report.promoted += 1;
            let mut problems = Vec::new();
            if let Some(violation) = replayed.violations.iter().find(|v| v.seq == entry.seq) {
                problems.push(Problem::BrokeLifecycle(violation.error));
            }
            let id = RecordId::new(entry.case_id, entry.seq);
            if is_shredded(&entries, entry) {
                report.shredded += 1;
                // The ledger only says so. `record_shredded` can be appended without destroying
                // anything, and a restore can bring a key back. A damaged key file is still one.
                if matches!(self.keystore.get(&id), Ok(_) | Err(KeyStoreError::Damaged)) {
                    problems.push(Problem::ShreddedButKeyPresent);
                }
            } else {
                match read_payload_from(&entries, self.keystore, self.payloads, &id) {
                    Err(err) => problems.push(Problem::Unreadable(err.to_string())),
                    Ok(payload) => match payload.to_value() {
                        Err(_) => problems.push(Problem::NotAGateRecord),
                        Ok(value) => match self.check_stored(entry, &value) {
                            Ok(note) => {
                                if problems.is_empty() {
                                    report.valid += 1;
                                }
                                report.overrides.extend(note);
                            }
                            Err(problem) => problems.push(problem),
                        },
                    },
                }
            }
            report
                .problems
                .extend(problems.into_iter().map(|problem| AuditProblem {
                    seq: entry.seq,
                    problem,
                }));
        }
        Ok(report)
    }

    /// The records of every promoted entry that passes the same checks as the audit, for the
    /// aggregate counts (Patch 18). Shredded records are left out, and so is any entry whose
    /// payload is missing, unreadable or written around the gate; each is counted, never opened
    /// further. Needs the KEK, because it opens the records.
    ///
    /// The values are the sealed `record` objects (taxonomy ids only, no free text). The order
    /// is the ledger's.
    pub fn records(&self) -> Result<GateRecords, PromotionError> {
        let entries = self
            .ledger
            .entries()
            .map_err(|err| PromotionError::Shred(ShredError::Ledger(err)))?;
        let mut found = GateRecords::default();
        for entry in entries
            .iter()
            .filter(|entry| entry.event_type == EventType::Promoted)
        {
            found.promoted += 1;
            if is_shredded(&entries, entry) {
                found.shredded += 1;
                continue;
            }
            let id = RecordId::new(entry.case_id, entry.seq);
            let record = read_payload_from(&entries, self.keystore, self.payloads, &id)
                .ok()
                .and_then(|payload| payload.to_value().ok())
                .filter(|value| self.check_stored(entry, value).is_ok())
                .and_then(|value| value.get("record").cloned());
            match record {
                Some(record) => found.records.push(record),
                None => found.not_counted += 1,
            }
        }
        Ok(found)
    }

    /// The combinations of the records already promoted, and how many promoted entries were not
    /// counted. Entries whose record was shredded are not records any more and are skipped.
    ///
    /// Only a record that passes the same checks as the audit is counted. A payload written
    /// around the gate (`nancy shred add --event promoted`) is not: counting it would let anyone
    /// with the KEK raise a group's size and so take a rare-combination flag away. An entry that
    /// is not counted can only make a group smaller and add a flag, never remove one.
    ///
    /// Uses `read_payload_from`, not `read_payload`: the caller holds the ledger's exclusive lock,
    /// and `read_payload` would wait for it forever.
    fn earlier_records(&self, history: &[Entry]) -> (Vec<Combination>, usize) {
        let mut combinations = Vec::new();
        let mut not_counted = 0;
        for entry in history
            .iter()
            .filter(|entry| entry.event_type == EventType::Promoted)
        {
            if is_shredded(history, entry) {
                continue;
            }
            let id = RecordId::new(entry.case_id, entry.seq);
            let combination = read_payload_from(history, self.keystore, self.payloads, &id)
                .ok()
                .and_then(|payload| payload.to_value().ok())
                .filter(|value| self.check_stored(entry, value).is_ok())
                .and_then(|value| value.get("record").and_then(Combination::of_record));
            match combination {
                Some(combination) => combinations.push(combination),
                None => not_counted += 1,
            }
        }
        (combinations, not_counted)
    }

    /// Is a stored payload a valid record of this gate? `Ok` carries a note if it was an override
    /// or used the exception, for the review of overrides at each release.
    fn check_stored(&self, entry: &Entry, value: &Value) -> Result<Option<DecisionNote>, Problem> {
        let object = value.as_object().ok_or(Problem::NotAGateRecord)?;
        let is_ours = object.get("kind").and_then(Value::as_str) == Some(PAYLOAD_KIND)
            && object.get("v").and_then(Value::as_u64) == Some(PAYLOAD_VERSION);
        if !is_ours {
            return Err(Problem::NotAGateRecord);
        }
        let record = object.get("record").ok_or(Problem::NotAGateRecord)?;
        let version = record.get("taxonomy_version").and_then(Value::as_str);
        if version.is_some_and(|version| version != self.taxonomy.version) {
            return Err(Problem::OtherTaxonomyVersion);
        }
        let issues = validate_record(self.taxonomy, record);
        if !issues.is_empty() {
            return Err(Problem::InvalidRecord(issues));
        }

        let mut wrong: Vec<String> = Vec::new();
        let names_this_case = object
            .get("transition")
            .map(|transition| {
                transition.get("case_id").and_then(Value::as_str)
                    == Some(entry.case_id.to_string().as_str())
                    && transition.get("to").and_then(Value::as_str) == Some("promoted")
            })
            .unwrap_or(false);
        if !names_this_case {
            wrong.push("the transition record does not name this case and `promoted`".into());
        }
        let Some(gate) = object.get("gate").and_then(Value::as_object) else {
            wrong.push("there is no `gate` section".into());
            return Err(Problem::InconsistentGate(wrong));
        };

        if gate.get("proposer_role").and_then(Value::as_str) != Some(entry.actor_role.as_str()) {
            wrong.push("`proposer_role` is not the entry's actor role".into());
        }
        let checklist = stored_checklist(gate.get("checklist"));
        if checklist.is_none() {
            wrong.push("the checklist is missing or incomplete".into());
        }
        let flags = stored_flags(gate.get("flags"));
        let acknowledged = stored_flags(gate.get("acknowledged"));
        let overridden = stored_flags(gate.get("overridden"));
        for (name, list) in [
            ("flags", &flags),
            ("acknowledged", &acknowledged),
            ("overridden", &overridden),
        ] {
            if list.is_none() {
                wrong.push(format!("`{name}` is missing or has an unknown flag code"));
            }
        }
        let second = stored_second(gate.get("second_approval"));
        if second.is_none() {
            wrong.push("`second_approval` is missing or malformed".into());
        }

        if let (Some(checklist), Some(flags), Some(acknowledged), Some(overridden), Some(second)) =
            (checklist, flags, acknowledged, overridden, second)
        {
            let terms = |axis: &str| -> Vec<String> {
                record
                    .get(axis)
                    .and_then(Value::as_array)
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| item.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default()
            };
            for flag in derived_flags(
                &terms("affected_group"),
                &terms("consent_quality"),
                checklist,
            ) {
                if !flags.contains(&flag) {
                    wrong.push(format!(
                        "the record and the checklist raise `{flag}`, but it is not listed"
                    ));
                }
            }
            // The same rules the gate applied, applied to what it stored.
            let stored = Assessment {
                flags: flags.iter().copied().collect(),
                k: 0,
                group_size: 0,
                compared: 0,
                unreadable: 0,
            };
            let decision = Decision {
                acknowledged,
                overrides: overridden.clone(),
                second: Some(second),
            };
            for issue in check_decision(&stored, entry.actor_role, Some(&decision)) {
                wrong.push(issue.to_string());
            }
            if wrong.is_empty() {
                let used_exception = second == Second::NoSecondPersonAvailable;
                if overridden.is_empty() && !used_exception {
                    return Ok(None);
                }
                return Ok(Some(DecisionNote {
                    seq: entry.seq,
                    proposer: entry.actor_role,
                    overridden: overridden.into_iter().collect(),
                    second: match second {
                        Second::Approver(role) => Some(role),
                        Second::NoSecondPersonAvailable => None,
                    },
                }));
            }
        }
        Err(Problem::InconsistentGate(wrong))
    }
}

/// What the decision in a form still lacks, given what the checklist raised. Empty means it
/// covers everything. This one function is used for a new promotion and for the audit of a stored
/// one, so the two cannot disagree about what a complete decision is.
pub fn check_decision(
    assessment: &Assessment,
    proposer: ActorRole,
    decision: Option<&Decision>,
) -> Vec<DecisionIssue> {
    let mut issues = Vec::new();
    let empty = Decision::default();
    let decision = match decision {
        Some(decision) => decision,
        None => {
            issues.push(DecisionIssue::NoDecision);
            &empty
        }
    };

    for flag in &assessment.flags {
        let acknowledged = decision.acknowledged.contains(flag);
        let overridden = decision.overrides.contains(flag);
        match flag.severity() {
            Severity::Blocked if overridden => {}
            Severity::Blocked if acknowledged => {
                issues.push(DecisionIssue::AcknowledgementIsNotEnough(*flag));
            }
            Severity::Blocked => issues.push(DecisionIssue::MissingOverride(*flag)),
            Severity::Flagged if overridden => issues.push(DecisionIssue::OverrideNotNeeded(*flag)),
            Severity::Flagged if acknowledged => {}
            Severity::Flagged => issues.push(DecisionIssue::MissingAcknowledgement(*flag)),
        }
    }
    let listed: BTreeSet<Flag> = decision
        .acknowledged
        .union(&decision.overrides)
        .copied()
        .collect();
    for flag in listed {
        if !assessment.has(flag) {
            issues.push(DecisionIssue::NotRaised(flag));
        }
    }

    let must_have_second = assessment
        .flags
        .iter()
        .copied()
        .find(|flag| flag.requires_second_approver());
    match decision.second {
        None => issues.push(DecisionIssue::SecondApprovalNotStated),
        Some(Second::Approver(ActorRole::System)) => issues.push(DecisionIssue::ApproverNotHuman),
        Some(Second::Approver(role)) if role == proposer => {
            issues.push(DecisionIssue::ApproverSameRole(role));
        }
        Some(Second::Approver(_)) => {}
        Some(Second::NoSecondPersonAvailable) => {
            if let Some(flag) = must_have_second {
                issues.push(DecisionIssue::SecondApproverRequired(flag));
            }
        }
    }
    issues
}

/// The payload of a `promoted` entry. `None` if the decision has no second approval, which
/// [`check_decision`] has already refused.
fn sealed_payload(
    case_id: CaseId,
    from: Option<State>,
    record: Value,
    assessment: &Assessment,
    form: &Form,
    proposer: ActorRole,
) -> Option<Value> {
    let second = match form.decision.as_ref()?.second? {
        Second::Approver(role) => json!({ "status": "approved", "role": role.as_str() }),
        Second::NoSecondPersonAvailable => {
            json!({ "status": "exception", "reason": NO_SECOND_PERSON })
        }
    };
    let codes = |severity: Severity| -> Vec<&'static str> {
        assessment
            .flags
            .iter()
            .filter(|flag| flag.severity() == severity)
            .map(|flag| flag.code())
            .collect()
    };
    let all: Vec<&str> = assessment.flags.iter().map(|flag| flag.code()).collect();
    let yes_no = |answer: bool| if answer { "yes" } else { "no" };
    Some(json!({
        "kind": PAYLOAD_KIND,
        "v": PAYLOAD_VERSION,
        "transition": transition_record(case_id, from, State::Promoted),
        "record": record,
        "gate": {
            "k": assessment.k,
            "proposer_role": proposer.as_str(),
            "checklist": {
                CHECKLIST_FIELDS[0]: yes_no(form.checklist.public_matter),
                CHECKLIST_FIELDS[1]: yes_no(form.checklist.small_employer),
                CHECKLIST_FIELDS[2]: yes_no(form.checklist.unique_public_timing),
            },
            "flags": all,
            "acknowledged": codes(Severity::Flagged),
            "overridden": codes(Severity::Blocked),
            "second_approval": second,
        }
    }))
}

fn stored_checklist(value: Option<&Value>) -> Option<Checklist> {
    let object = value?.as_object()?;
    let answer = |name: &str| match object.get(name)?.as_str()? {
        "yes" => Some(true),
        "no" => Some(false),
        _ => None,
    };
    Some(Checklist {
        public_matter: answer(CHECKLIST_FIELDS[0])?,
        small_employer: answer(CHECKLIST_FIELDS[1])?,
        unique_public_timing: answer(CHECKLIST_FIELDS[2])?,
    })
}

fn stored_flags(value: Option<&Value>) -> Option<BTreeSet<Flag>> {
    let mut out = BTreeSet::new();
    for item in value?.as_array()? {
        if !out.insert(Flag::from_code(item.as_str()?)?) {
            return None; // listed twice
        }
    }
    Some(out)
}

fn stored_second(value: Option<&Value>) -> Option<Second> {
    let object = value?.as_object()?;
    match object.get("status")?.as_str()? {
        "approved" => Some(Second::Approver(
            object.get("role")?.as_str()?.parse::<ActorRole>().ok()?,
        )),
        "exception" if object.get("reason")?.as_str()? == NO_SECOND_PERSON => {
            Some(Second::NoSecondPersonAvailable)
        }
        _ => None,
    }
}

/// An override, or a promotion that used the no-second-person exception, for the review of
/// overrides at each release (red line 17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionNote {
    /// The ledger `seq` of the `promoted` entry.
    pub seq: u64,
    pub proposer: ActorRole,
    /// The blocked flags that were overridden.
    pub overridden: Vec<Flag>,
    /// The second approver's role, or `None` for the exception.
    pub second: Option<ActorRole>,
}

/// What is wrong with one `promoted` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The record could not be opened: no key, no ciphertext, wrong key, or a commitment that is
    /// not the ledger's. The text is the store's own message, which holds no content.
    Unreadable(String),
    /// It opens, but it is not a record of this gate.
    NotAGateRecord,
    /// It was made with another taxonomy version; audit it with that one.
    OtherTaxonomyVersion,
    /// The record does not match the incident schema.
    InvalidRecord(Vec<String>),
    /// The gate's own section is incomplete, or its decision does not cover its flags.
    InconsistentGate(Vec<String>),
    /// The lifecycle state machine would have refused this entry.
    BrokeLifecycle(TransitionError),
    /// The ledger says the record was shredded, but the key store still holds its key.
    ShreddedButKeyPresent,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::Unreadable(why) => write!(f, "not backed by a readable record: {why}"),
            Problem::NotAGateRecord => write!(
                f,
                "its record is not one made by the promotion gate (written around it?)"
            ),
            Problem::OtherTaxonomyVersion => {
                write!(f, "made with another taxonomy version; audit with that one")
            }
            Problem::InvalidRecord(issues) => {
                write!(
                    f,
                    "its record does not match the incident schema: {}",
                    issues.join("; ")
                )
            }
            Problem::InconsistentGate(issues) => {
                write!(
                    f,
                    "its gate section is not consistent: {}",
                    issues.join("; ")
                )
            }
            Problem::BrokeLifecycle(err) => write!(f, "it breaks the lifecycle rules: {err}"),
            Problem::ShreddedButKeyPresent => write!(
                f,
                "the ledger says it was shredded, but its key is still in the key store (a \
                 restore, or a `record_shredded` entry written without shredding): find out \
                 which, then run `nancy shred replay`"
            ),
        }
    }
}

/// One problem and the entry it is about.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditProblem {
    pub seq: u64,
    pub problem: Problem,
}

/// The result of [`Gate::audit`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AuditReport {
    /// `promoted` entries in the ledger.
    pub promoted: usize,
    /// Backed by a valid record of this gate.
    pub valid: usize,
    /// Whose record was shredded (nothing left to check).
    pub shredded: usize,
    pub problems: Vec<AuditProblem>,
    /// Overrides and exceptions, to read at each release.
    pub overrides: Vec<DecisionNote>,
}

impl AuditReport {
    pub fn is_clean(&self) -> bool {
        self.problems.is_empty()
    }
}
