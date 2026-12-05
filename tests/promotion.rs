// SPDX-License-Identifier: AGPL-3.0-or-later
//! The promotion gate through the public library API (Patch 13). Everything here is synthetic.
//!
//! What these tests pin, by the patch's acceptance list: no free text in the output; risky
//! synthetic records are flagged; a blocked record cannot be promoted without a logged override
//! and a second approver; the ledger event is written and each record has its own key; and a
//! refusal writes nothing anywhere.

use std::fs;
use std::path::Path;
use std::sync::{Arc, Barrier};
use std::thread;

use nancy::ledger::{ActorRole, CaseId, EventType, Ledger};
use nancy::lifecycle::{record_transition, replay, LifecycleError, State, TransitionError};
use nancy::promotion::{
    check_decision, validate_record, Decision, DecisionIssue, Flag, Form, Gate, Problem, Promoted,
    PromotionError, Second, K_PLACEHOLDER, PAYLOAD_KIND, QUASI_IDENTIFIERS,
};
use nancy::shred::{
    append_with_payload, read_payload, replay_shredded, shred_record, Kek, KeyStore, PayloadStore,
    RecordId,
};
use nancy::taxonomy::build::{compile, incident_schema, CompiledTaxonomy};
use serde_json::{json, Value};

fn taxonomy() -> CompiledTaxonomy {
    compile(Path::new("taxonomy/v0")).expect("the shipped taxonomy compiles")
}

struct Rig {
    dir: tempfile::TempDir,
    ledger: Ledger,
    keys: KeyStore,
    payloads: PayloadStore,
    taxonomy: CompiledTaxonomy,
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
            taxonomy: taxonomy(),
        }
    }

    fn gate(&self) -> Gate<'_> {
        Gate::new(&self.ledger, &self.keys, &self.payloads, &self.taxonomy)
    }

    fn step(&self, case: CaseId, event: EventType) {
        record_transition(
            &self.ledger,
            &self.keys,
            &self.payloads,
            case,
            event,
            ActorRole::Custodian,
        )
        .unwrap();
    }

    /// A new case that is `triaged`, so it may be promoted.
    fn triaged(&self) -> CaseId {
        let case = CaseId::random().unwrap();
        self.step(case, EventType::Reported);
        self.step(case, EventType::Triaged);
        case
    }

    fn parse(&self, value: &Value) -> Form {
        Form::parse(&self.taxonomy, value).expect("the form is valid")
    }

    fn promote(
        &self,
        gate: &Gate<'_>,
        case: CaseId,
        role: ActorRole,
        value: &Value,
    ) -> Result<Promoted, PromotionError> {
        gate.promote(case, role, &self.parse(value))
    }

    /// Every file on disk that a refused promotion could touch.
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

// ---------------------------------------------------------------------------------- forms

/// A valid form whose checklist raises nothing, apart from rarity while few records exist.
fn base(period: &str) -> Value {
    json!({
        "occurred_period": period,
        "affected_group": ["adult_consumer"],
        "consent_quality": ["bundled_in_terms"],
        "context": ["consumer_recreational"],
        "data_layer": ["derived_metric"],
        "harm_status": ["realized"],
        "harm_type": ["surveillance"],
        "permanence": ["functional"],
        "regime": ["law_19628"],
        "remedy_status": ["none_sought"],
        "right_affected": ["mental_privacy"],
        "checklist": {
            "public_matter": "no",
            "small_employer": "no",
            "unique_public_timing": "no"
        }
    })
}

fn with(mut form: Value, key: &str, value: Value) -> Value {
    form[key] = value;
    form
}

fn with_answer(mut form: Value, question: &str, answer: &str) -> Value {
    form["checklist"][question] = json!(answer);
    form
}

fn decided(form: Value, decision: Value) -> Value {
    with(form, "decision", decision)
}

fn override_rare() -> Value {
    json!({
        "overrides": ["rare_combination"],
        "second_approval": { "role": "custodian" }
    })
}

fn issues_of(result: Result<Promoted, PromotionError>) -> Vec<DecisionIssue> {
    match result {
        Err(PromotionError::Decision(issues)) => issues,
        Ok(_) => panic!("expected a refusal, but the record was promoted"),
        Err(other) => panic!("expected a decision refusal, got: {other}"),
    }
}

const MARKER: &str = "ZQXJ-FREE-TEXT-MARKER-7731";

#[test]
fn a_valid_form_is_read_and_a_filled_in_template_round_trips() {
    let tax = taxonomy();
    let form = Form::parse(&tax, &base("2026-03")).unwrap();
    assert_eq!(form.occurred_period, "2026-03");
    assert_eq!(form.terms("harm_type"), ["surveillance"]);
    assert!(form.decision.is_none());

    // The template is deliberately not a valid form: nothing is answered.
    let blank = nancy::promotion::template(&tax);
    let err = Form::parse(&tax, &blank).unwrap_err();
    assert!(err.issues.iter().any(|i| i.field == "occurred_period"));
    assert!(err
        .issues
        .iter()
        .any(|i| i.field == "checklist.public_matter"));
    assert!(!err.issues.iter().any(|i| i.field.starts_with("decision")));
}

#[test]
fn no_error_message_quotes_what_the_person_typed() {
    let tax = taxonomy();
    let mut form = base("2026");
    form[MARKER] = json!("x");
    form["harm_type"] = json!([MARKER, "surveillance", "surveillance"]);
    form["affected_group"] = json!([MARKER]);
    form["context"] = json!(MARKER);
    form["occurred_period"] = json!(MARKER);
    form["checklist"][MARKER] = json!(MARKER);
    form["checklist"]["public_matter"] = json!(MARKER);
    form["decision"] = json!({
        "acknowledged": [MARKER],
        "overrides": MARKER,
        "second_approval": { MARKER: MARKER },
        MARKER: 1
    });
    let err = Form::parse(&tax, &form).unwrap_err();
    assert!(err.issues.len() >= 8, "every problem is reported: {err}");
    let text = format!("{err}\n{err:?}");
    assert!(!text.contains(MARKER), "an error echoed typed text: {text}");

    // Nor does the form's Debug output.
    let good = Form::parse(&tax, &base("2026")).unwrap();
    assert!(!format!("{good:?}").contains("surveillance"));
}

#[test]
fn the_form_has_no_field_that_takes_text_and_refuses_unknown_ones() {
    let tax = taxonomy();
    for extra in [
        "notes",
        "name",
        "email",
        "record_id",
        "taxonomy_version",
        "description",
    ] {
        let form = with(base("2026"), extra, json!("anything"));
        let err = Form::parse(&tax, &form).unwrap_err();
        assert_eq!(err.issues.len(), 1, "{extra}");
        assert_eq!(err.issues[0].field, "form");
    }
    // Every value on an axis must be an active taxonomy term; free words are not.
    for bad in [
        json!(["surveillance!"]),
        json!(["Surveillance"]),
        json!([""]),
        json!([3]),
    ] {
        assert!(Form::parse(&tax, &with(base("2026"), "harm_type", bad)).is_err());
    }
    // A period is a year or a year and month, never a day.
    for bad in ["2026-03-04", "March 2026", "", "2026-13"] {
        assert!(Form::parse(&tax, &with(base("2026"), "occurred_period", json!(bad))).is_err());
    }
    // An unanswered question is not "no".
    for missing in ["public_matter", "small_employer", "unique_public_timing"] {
        let mut form = base("2026");
        form["checklist"].as_object_mut().unwrap().remove(missing);
        assert!(Form::parse(&tax, &form).is_err(), "{missing}");
        assert!(Form::parse(&tax, &with_answer(base("2026"), missing, "maybe")).is_err());
    }
}

#[test]
fn the_record_has_exactly_the_schema_fields_and_only_taxonomy_values() {
    let rig = Rig::new();
    let case = rig.triaged();
    let gate = rig.gate();
    let form = decided(base("2026-03"), override_rare());
    let done = rig
        .promote(&gate, case, ActorRole::Recipient, &form)
        .unwrap();
    let payload = read_payload(&rig.ledger, &rig.keys, &rig.payloads, &done.appended.record)
        .unwrap()
        .to_value()
        .unwrap();
    let record = &payload["record"];
    let object = record.as_object().unwrap();

    let schema = incident_schema(&rig.taxonomy);
    let mut schema_fields: Vec<&str> = schema["properties"]
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    let mut record_fields: Vec<&str> = object.keys().map(String::as_str).collect();
    schema_fields.sort_unstable();
    record_fields.sort_unstable();
    assert_eq!(
        record_fields, schema_fields,
        "no field beyond the schema's, none missing"
    );

    // Every string is a taxonomy id, the taxonomy version, a period or the random id.
    let mut ids: Vec<&str> = Vec::new();
    for axis in &rig.taxonomy.axes {
        ids.extend(axis.terms.iter().map(|term| term.id.as_str()));
    }
    for (key, value) in object {
        match key.as_str() {
            "taxonomy_version" => assert_eq!(value, &json!(rig.taxonomy.version)),
            "occurred_period" => assert!(nancy::promotion::is_period(value.as_str().unwrap())),
            "record_id" => assert!(value.as_str().unwrap().parse::<CaseId>().is_ok()),
            _ => {
                for term in value.as_array().unwrap() {
                    assert!(ids.contains(&term.as_str().unwrap()), "{key}: not a term");
                }
            }
        }
    }
    // The record id is random: it is neither the case id nor anything the form held.
    assert_ne!(object["record_id"].as_str().unwrap(), case.to_string());

    // The generated JSON Schema, run by a real validator, agrees.
    let validator = jsonschema::validator_for(&schema).unwrap();
    assert!(
        validator.is_valid(record),
        "the record fails the generated schema"
    );
    assert!(validate_record(&rig.taxonomy, record).is_empty());

    // The rest of the payload holds codes, roles, yes/no and integers: no text either.
    fn walk(value: &Value, strings: &mut Vec<String>) {
        match value {
            Value::String(text) => strings.push(text.clone()),
            Value::Array(items) => items.iter().for_each(|item| walk(item, strings)),
            Value::Object(map) => map.values().for_each(|item| walk(item, strings)),
            _ => {}
        }
    }
    let mut strings = Vec::new();
    walk(&payload["gate"], &mut strings);
    walk(&payload["transition"], &mut strings);
    let mut allowed: Vec<String> = vec!["yes", "no", "approved", PAYLOAD_KIND]
        .into_iter()
        .map(String::from)
        .collect();
    allowed.extend(Flag::ALL.iter().map(|flag| flag.code().to_string()));
    allowed.extend(ActorRole::ALL.iter().map(|role| role.as_str().to_string()));
    allowed
        .extend(["lifecycle_transition", "triaged", "promoted", "none_sought"].map(String::from));
    allowed.push(case.to_string());
    for text in strings {
        assert!(
            allowed.contains(&text),
            "unexpected string in the sealed record"
        );
    }
}

/// The hand-written validator and the real generated schema must give the same verdict.
#[test]
fn validate_record_agrees_with_the_generated_schema() {
    let tax = taxonomy();
    let schema = incident_schema(&tax);
    let validator = jsonschema::validator_for(&schema).unwrap();
    let good = Form::parse(&tax, &base("2026-03"))
        .unwrap()
        .to_record(&tax, CaseId::random().unwrap());
    assert!(validator.is_valid(&good) && validate_record(&tax, &good).is_empty());

    let mut cases: Vec<Value> = Vec::new();
    let mutate = |f: &dyn Fn(&mut Value)| {
        let mut value = good.clone();
        f(&mut value);
        value
    };
    cases.push(mutate(&|v| v["extra"] = json!("x")));
    cases.push(mutate(&|v| {
        v.as_object_mut().unwrap().remove("record_id");
    }));
    cases.push(mutate(&|v| {
        v.as_object_mut().unwrap().remove("harm_type");
    }));
    cases.push(mutate(&|v| v["taxonomy_version"] = json!("9.9.9")));
    cases.push(mutate(&|v| v["record_id"] = json!("not-a-uuid")));
    cases.push(mutate(&|v| {
        v["record_id"] = json!("00000000-0000-1000-8000-000000000001")
    }));
    cases.push(mutate(&|v| v["occurred_period"] = json!("2026-03-04")));
    cases.push(mutate(&|v| v["occurred_period"] = json!("2026-13")));
    cases.push(mutate(&|v| v["occurred_period"] = json!(2026)));
    cases.push(mutate(&|v| {
        v["harm_type"] = json!(["surveillance", "surveillance"])
    }));
    cases.push(mutate(&|v| v["harm_type"] = json!(["not_a_term"])));
    cases.push(mutate(&|v| v["harm_type"] = json!("surveillance")));
    cases.push(mutate(&|v| v["harm_type"] = json!([1])));
    cases.push(json!([]));
    cases.push(json!({}));
    for (index, record) in cases.iter().enumerate() {
        let schema_says = validator.is_valid(record);
        let ours = validate_record(&tax, record).is_empty();
        assert_eq!(ours, schema_says, "case {index} disagrees: {record}");
        assert!(!schema_says, "case {index} was meant to be invalid");
    }
    for period in [
        "1999", "2026", "2026-09", "2026-10", "2026-12", "2026\n", "2100",
    ] {
        let record = mutate(&|v| v["occurred_period"] = json!(period));
        assert_eq!(
            validate_record(&tax, &record).is_empty(),
            validator.is_valid(&record),
            "period {period:?}"
        );
    }
}

#[test]
fn the_taxonomy_ids_the_checklist_relies_on_exist() {
    let tax = taxonomy();
    let has = |axis: &str, term: &str| {
        tax.axes
            .iter()
            .find(|a| a.id == axis)
            .is_some_and(|a| a.active_terms().any(|t| t.id == term))
    };
    assert!(has("affected_group", "minor"));
    assert!(has("consent_quality", "guardian_consent_missing"));
    for axis in QUASI_IDENTIFIERS
        .iter()
        .filter(|a| **a != "occurred_period")
    {
        assert!(
            tax.axes.iter().any(|a| a.id == *axis),
            "the taxonomy lost `{axis}`"
        );
    }
}

// ----------------------------------------------------------------------------- the gate

#[test]
fn a_rare_record_is_blocked_and_a_refusal_writes_nothing() {
    let rig = Rig::new();
    let case = rig.triaged();
    let gate = rig.gate();
    let before = rig.snapshot();

    // No decision at all.
    let issues = issues_of(rig.promote(&gate, case, ActorRole::Recipient, &base("2026")));
    assert!(issues.contains(&DecisionIssue::NoDecision));
    assert!(issues.contains(&DecisionIssue::MissingOverride(Flag::RareCombination)));
    assert!(issues.contains(&DecisionIssue::SecondApprovalNotStated));
    assert_eq!(rig.snapshot(), before, "a refusal changed a file");

    // Acknowledging a blocked flag is not an override.
    let form = decided(
        base("2026"),
        json!({"acknowledged": ["rare_combination"], "second_approval": {"role": "custodian"}}),
    );
    let issues = issues_of(rig.promote(&gate, case, ActorRole::Recipient, &form));
    assert!(issues.contains(&DecisionIssue::AcknowledgementIsNotEnough(
        Flag::RareCombination
    )));
    assert!(!issues.contains(&DecisionIssue::NotRaised(Flag::RareCombination)));
    assert_eq!(rig.snapshot(), before);

    // An override without a second approver is not enough, and the exception is not allowed.
    let form = decided(
        base("2026"),
        json!({"overrides": ["rare_combination"],
               "second_approval": {"exception": "no_second_person_available"}}),
    );
    let issues = issues_of(rig.promote(&gate, case, ActorRole::Recipient, &form));
    assert_eq!(
        issues,
        [DecisionIssue::SecondApproverRequired(Flag::RareCombination)]
    );
    assert_eq!(rig.snapshot(), before);

    let form = decided(base("2026"), json!({"overrides": ["rare_combination"]}));
    let issues = issues_of(rig.promote(&gate, case, ActorRole::Recipient, &form));
    assert_eq!(issues, [DecisionIssue::SecondApprovalNotStated]);
    assert_eq!(rig.snapshot(), before);

    // The case is still triaged and can still be promoted properly.
    assert_eq!(
        replay(&rig.ledger.entries().unwrap()).state_of(case),
        Some(State::Triaged)
    );
    let done = rig
        .promote(
            &gate,
            case,
            ActorRole::Recipient,
            &decided(base("2026"), override_rare()),
        )
        .unwrap();
    assert_eq!(done.from, Some(State::Triaged));
    assert_eq!(done.assessment.flags, [Flag::RareCombination]);
}

#[test]
fn the_second_approver_must_be_a_different_human_role() {
    let rig = Rig::new();
    let gate = rig.gate();
    let try_with = |role: &str, proposer: ActorRole| {
        let case = rig.triaged();
        let form = decided(
            base("2026"),
            json!({"overrides": ["rare_combination"], "second_approval": {"role": role}}),
        );
        rig.promote(&gate, case, proposer, &form)
    };
    assert_eq!(
        issues_of(try_with("recipient", ActorRole::Recipient)),
        [DecisionIssue::ApproverSameRole(ActorRole::Recipient)]
    );
    assert_eq!(
        issues_of(try_with("system", ActorRole::Recipient)),
        [DecisionIssue::ApproverNotHuman]
    );
    // `system` cannot be the one promoting either: no automatic promotion (red line 4).
    assert!(matches!(
        try_with("custodian", ActorRole::System),
        Err(PromotionError::RoleNotAllowed(ActorRole::System))
    ));
    for ok in ["custodian", "lawyer", "maintainer"] {
        try_with(ok, ActorRole::Recipient).unwrap();
    }
}

#[test]
fn every_risky_synthetic_case_is_flagged_with_what_it_demands() {
    let rig = Rig::new();
    let gate = rig.gate().with_k(2);
    // A second record with the same combination first, so that rarity does not hide the rest.
    let seed = rig.triaged();
    rig.promote(
        &gate,
        seed,
        ActorRole::Recipient,
        &decided(base("2026"), override_rare()),
    )
    .unwrap();

    struct Risky {
        form: Value,
        flag: Flag,
    }
    let risky = [
        Risky {
            form: with_answer(base("2026"), "public_matter", "yes"),
            flag: Flag::PublicMatter,
        },
        Risky {
            form: with_answer(base("2026"), "small_employer", "yes"),
            flag: Flag::SmallEmployer,
        },
        Risky {
            form: with_answer(base("2026"), "unique_public_timing", "yes"),
            flag: Flag::UniqueTiming,
        },
        Risky {
            form: with(base("2026"), "affected_group", json!(["minor"])),
            flag: Flag::Minor,
        },
        Risky {
            form: with(
                base("2026"),
                "consent_quality",
                json!(["guardian_consent_missing"]),
            ),
            flag: Flag::Minor,
        },
        Risky {
            form: with(base("2026"), "harm_type", json!(["coerced_collection"])),
            flag: Flag::RareCombination,
        },
        Risky {
            form: base("2027"),
            flag: Flag::RareCombination,
        },
    ];
    for risk in risky {
        let case = rig.triaged();
        let before = rig.snapshot();
        let form = rig.parse(&risk.form);
        let evaluation = gate.check(case, ActorRole::Recipient, &form).unwrap();
        assert!(
            evaluation.assessment.has(risk.flag),
            "{} was not flagged",
            risk.flag
        );
        assert!(!evaluation.issues.is_empty());
        let issues = issues_of(gate.promote(case, ActorRole::Recipient, &form));
        let demand = match risk.flag.severity() {
            nancy::promotion::Severity::Blocked => DecisionIssue::MissingOverride(risk.flag),
            nancy::promotion::Severity::Flagged => DecisionIssue::MissingAcknowledgement(risk.flag),
        };
        assert!(issues.contains(&demand), "{}: {issues:?}", risk.flag);
        assert_eq!(
            rig.snapshot(),
            before,
            "{}: a refusal wrote something",
            risk.flag
        );
    }

    // A clean record is not flagged at all (the seed has the same combination, k = 2).
    let case = rig.triaged();
    let clean = rig.parse(&base("2026"));
    let evaluation = gate.check(case, ActorRole::Recipient, &clean).unwrap();
    assert!(evaluation.assessment.flags.is_empty());
    assert_eq!(evaluation.assessment.group_size, 2);
    assert_eq!(
        evaluation.issues,
        [
            DecisionIssue::NoDecision,
            DecisionIssue::SecondApprovalNotStated
        ]
    );
}

#[test]
fn a_minor_is_flagged_and_always_needs_a_real_second_approver() {
    let rig = Rig::new();
    let gate = rig.gate().with_k(2);
    let minor = with(base("2026"), "affected_group", json!(["minor"]));
    // Make the combination non-rare, so only the minor flag is raised.
    let seed = rig.triaged();
    rig.promote(
        &gate,
        seed,
        ActorRole::Recipient,
        &decided(
            minor.clone(),
            json!({"acknowledged": ["minor"], "overrides": ["rare_combination"],
                   "second_approval": {"role": "lawyer"}}),
        ),
    )
    .unwrap();

    let case = rig.triaged();
    let ack_only = decided(
        minor.clone(),
        json!({"acknowledged": ["minor"], "second_approval": {"exception": "no_second_person_available"}}),
    );
    assert_eq!(
        issues_of(rig.promote(&gate, case, ActorRole::Recipient, &ack_only)),
        [DecisionIssue::SecondApproverRequired(Flag::Minor)]
    );
    let missing_ack = decided(
        minor.clone(),
        json!({"second_approval": {"role": "lawyer"}}),
    );
    assert_eq!(
        issues_of(rig.promote(&gate, case, ActorRole::Recipient, &missing_ack)),
        [DecisionIssue::MissingAcknowledgement(Flag::Minor)]
    );
    let overridden = decided(
        minor.clone(),
        json!({"overrides": ["minor"], "second_approval": {"role": "lawyer"}}),
    );
    let issues = issues_of(rig.promote(&gate, case, ActorRole::Recipient, &overridden));
    assert!(issues.contains(&DecisionIssue::OverrideNotNeeded(Flag::Minor)));
    let ok = decided(
        minor,
        json!({"acknowledged": ["minor"], "second_approval": {"role": "lawyer"}}),
    );
    let done = rig.promote(&gate, case, ActorRole::Recipient, &ok).unwrap();
    assert_eq!(done.assessment.flags, [Flag::Minor]);
}

#[test]
fn a_decision_cannot_list_flags_the_checklist_did_not_raise() {
    let rig = Rig::new();
    let gate = rig.gate().with_k(2);
    let seed = rig.triaged();
    rig.promote(
        &gate,
        seed,
        ActorRole::Recipient,
        &decided(base("2026"), override_rare()),
    )
    .unwrap();
    let case = rig.triaged();
    let form = decided(
        base("2026"),
        json!({"acknowledged": ["minor"], "overrides": ["public_matter"],
               "second_approval": {"role": "custodian"}}),
    );
    let issues = issues_of(rig.promote(&gate, case, ActorRole::Recipient, &form));
    assert!(issues.contains(&DecisionIssue::NotRaised(Flag::Minor)));
    assert!(issues.contains(&DecisionIssue::NotRaised(Flag::PublicMatter)));
}

#[test]
fn a_clean_record_may_use_the_no_second_person_exception_and_it_is_recorded() {
    let rig = Rig::new();
    let gate = rig.gate().with_k(2);
    let seed = rig.triaged();
    rig.promote(
        &gate,
        seed,
        ActorRole::Recipient,
        &decided(base("2026"), override_rare()),
    )
    .unwrap();
    let case = rig.triaged();
    let form = decided(
        base("2026"),
        json!({"second_approval": {"exception": "no_second_person_available"}}),
    );
    let done = rig
        .promote(&gate, case, ActorRole::Recipient, &form)
        .unwrap();
    assert!(done.assessment.flags.is_empty());
    let payload = read_payload(&rig.ledger, &rig.keys, &rig.payloads, &done.appended.record)
        .unwrap()
        .to_value()
        .unwrap();
    assert_eq!(
        payload["gate"]["second_approval"],
        json!({"status": "exception", "reason": "no_second_person_available"})
    );
    // The audit lists exceptions for the release review.
    let report = gate.audit().unwrap();
    assert!(report.is_clean(), "{:?}", report.problems);
    assert_eq!(
        report
            .overrides
            .iter()
            .filter(|n| n.second.is_none())
            .count(),
        1
    );
}

#[test]
fn the_ledger_event_is_written_and_each_record_has_its_own_key() {
    let rig = Rig::new();
    let gate = rig.gate();
    let (a, b) = (rig.triaged(), rig.triaged());
    let form = decided(base("2026"), override_rare());
    let first = rig.promote(&gate, a, ActorRole::Recipient, &form).unwrap();
    let second = rig.promote(&gate, b, ActorRole::Recipient, &form).unwrap();

    let entries = rig.ledger.entries().unwrap();
    for done in [&first, &second] {
        let entry = &entries[done.appended.entry.seq as usize];
        assert_eq!(entry.event_type, EventType::Promoted);
        assert_eq!(entry.actor_role, ActorRole::Recipient);
        assert_eq!(entry, &done.appended.entry);
    }
    assert!(rig.ledger.verify().unwrap().error.is_none());
    assert!(replay(&entries).violations.is_empty());
    assert_eq!(replay(&entries).state_of(a), Some(State::Promoted));

    // Same form, different commitments and different stored bytes: a salt and a key per record.
    assert_ne!(
        first.appended.entry.payload_commitment,
        second.appended.entry.payload_commitment
    );
    let key_files: Vec<_> = fs::read_dir(rig.dir.path().join("keys")).unwrap().collect();
    assert!(key_files.len() >= 2);
    let sealed = |id: &RecordId| rig.payloads.get(id).unwrap();
    assert_ne!(
        sealed(&first.appended.record),
        sealed(&second.appended.record)
    );

    // Shredding one leaves the other readable, and the shredded one no longer counts.
    shred_record(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &first.appended.record,
        ActorRole::Custodian,
    )
    .unwrap();
    assert!(read_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &first.appended.record
    )
    .is_err());
    assert!(read_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &second.appended.record
    )
    .is_ok());
    let c = rig.triaged();
    let evaluation = gate
        .check(c, ActorRole::Recipient, &rig.parse(&base("2026")))
        .unwrap();
    assert_eq!(
        evaluation.assessment.compared, 1,
        "the shredded record is not compared"
    );
    assert_eq!(evaluation.assessment.unreadable, 0);
    assert_eq!(evaluation.assessment.group_size, 2);
    let report = gate.audit().unwrap();
    assert_eq!((report.promoted, report.shredded, report.valid), (2, 1, 1));
    assert!(report.is_clean());
}

#[test]
fn uniqueness_counts_records_that_share_the_combination() {
    let rig = Rig::new();
    let gate = rig.gate().with_k(3);
    let form = decided(base("2026-03"), override_rare());
    let flags: Vec<Vec<Flag>> = (0..4)
        .map(|n| {
            let case = rig.triaged();
            let form = if n < 2 {
                form.clone()
            } else {
                decided(
                    base("2026-03"),
                    json!({"second_approval": {"exception": "no_second_person_available"}}),
                )
            };
            rig.promote(&gate, case, ActorRole::Recipient, &form)
                .unwrap()
                .assessment
                .flags
        })
        .collect();
    // Groups of 1 and 2 are below k = 3; the third and fourth records reach it.
    assert_eq!(flags[0], [Flag::RareCombination]);
    assert_eq!(flags[1], [Flag::RareCombination]);
    assert!(flags[2].is_empty() && flags[3].is_empty());

    // A different period, group or harm type is a different combination.
    for different in [
        base("2026-04"),
        base("2026"),
        with(
            base("2026-03"),
            "harm_type",
            json!(["surveillance", "purpose_creep"]),
        ),
        with(base("2026-03"), "affected_group", json!(["worker"])),
        with(base("2026-03"), "context", json!(["workplace"])),
    ] {
        let case = rig.triaged();
        let evaluation = gate
            .check(case, ActorRole::Recipient, &rig.parse(&different))
            .unwrap();
        assert!(evaluation.assessment.has(Flag::RareCombination));
        assert_eq!(evaluation.assessment.group_size, 1);
    }
    // Values that are not quasi-identifiers do not split groups.
    let case = rig.triaged();
    let other = with(base("2026-03"), "data_layer", json!(["raw_signal"]));
    let evaluation = gate
        .check(case, ActorRole::Recipient, &rig.parse(&other))
        .unwrap();
    assert_eq!(evaluation.assessment.group_size, 5);
    // And the order a person lists values in does not matter.
    let a = with(
        base("2026-03"),
        "harm_type",
        json!(["surveillance", "purpose_creep"]),
    );
    let b = with(
        base("2026-03"),
        "harm_type",
        json!(["purpose_creep", "surveillance"]),
    );
    assert_eq!(
        rig.parse(&a).terms("harm_type"),
        rig.parse(&b).terms("harm_type")
    );
}

#[test]
fn the_threshold_cannot_be_switched_off() {
    let rig = Rig::new();
    assert_eq!(rig.gate().k(), K_PLACEHOLDER);
    assert_eq!(rig.gate().with_k(0).k(), 2);
    assert_eq!(rig.gate().with_k(1).k(), 2);
    let case = rig.triaged();
    let evaluation = rig
        .gate()
        .with_k(1)
        .check(case, ActorRole::Recipient, &rig.parse(&base("2026")))
        .unwrap();
    assert!(evaluation.assessment.has(Flag::RareCombination));
}

#[test]
fn only_a_triaged_case_can_be_promoted_and_only_once() {
    let rig = Rig::new();
    let gate = rig.gate();
    let form = decided(base("2026"), override_rare());

    let unknown = CaseId::random().unwrap();
    let before = rig.snapshot();
    assert!(matches!(
        rig.promote(&gate, unknown, ActorRole::Recipient, &form),
        Err(PromotionError::Transition(
            TransitionError::MustStartWithReported { .. }
        ))
    ));
    let reported = CaseId::random().unwrap();
    rig.step(reported, EventType::Reported);
    let before_reported = rig.snapshot();
    assert!(matches!(
        rig.promote(&gate, reported, ActorRole::Recipient, &form),
        Err(PromotionError::Transition(TransitionError::Illegal {
            from: State::Reported,
            ..
        }))
    ));
    assert_eq!(rig.snapshot(), before_reported);
    assert_ne!(before, before_reported);

    let case = rig.triaged();
    rig.promote(&gate, case, ActorRole::Recipient, &form)
        .unwrap();
    let after = rig.snapshot();
    assert!(matches!(
        rig.promote(&gate, case, ActorRole::Recipient, &form),
        Err(PromotionError::Transition(TransitionError::Illegal {
            from: State::Promoted,
            ..
        }))
    ));
    assert_eq!(rig.snapshot(), after);

    // A closed case cannot be promoted.
    let closed = rig.triaged();
    rig.step(closed, EventType::Closed);
    assert!(matches!(
        rig.promote(&gate, closed, ActorRole::Recipient, &form),
        Err(PromotionError::Transition(
            TransitionError::CaseClosed { .. }
        ))
    ));
    // Promotion is optional in the lifecycle: the case goes on to a route afterwards.
    rig.step(case, EventType::LegalRouteChosen);
    assert!(replay(&rig.ledger.entries().unwrap()).violations.is_empty());
}

#[test]
fn a_plain_lifecycle_transition_cannot_promote() {
    let rig = Rig::new();
    let case = rig.triaged();
    let before = rig.snapshot();
    let result = record_transition(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        case,
        EventType::Promoted,
        ActorRole::Custodian,
    );
    assert!(matches!(result, Err(LifecycleError::PromotionNeedsGate)));
    assert_eq!(rig.snapshot(), before);
    assert_eq!(
        replay(&rig.ledger.entries().unwrap()).state_of(case),
        Some(State::Triaged)
    );
}

/// Several writers promote the same case at once: the state check and the append are one action,
/// so one is allowed. It also shows that reading the earlier records under the ledger's lock does
/// not wait for that lock forever.
#[test]
fn racing_promotions_of_one_case_allow_exactly_one() {
    const WRITERS: usize = 6;
    let rig = Arc::new(Rig::new());
    // An earlier promoted record, so each writer has something to read under the lock.
    let earlier = rig.triaged();
    rig.promote(
        &rig.gate(),
        earlier,
        ActorRole::Recipient,
        &decided(base("2027"), override_rare()),
    )
    .unwrap();
    let case = rig.triaged();
    let barrier = Arc::new(Barrier::new(WRITERS));
    let handles: Vec<_> = (0..WRITERS)
        .map(|_| {
            let (rig, barrier) = (Arc::clone(&rig), Arc::clone(&barrier));
            thread::spawn(move || {
                let form = rig.parse(&decided(base("2026"), override_rare()));
                barrier.wait();
                rig.gate()
                    .promote(case, ActorRole::Recipient, &form)
                    .map(|_| ())
            })
        })
        .collect();
    let results: Vec<_> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let allowed = results.iter().filter(|r| r.is_ok()).count();
    assert_eq!(allowed, 1, "{results:?}");
    let refused = results
        .iter()
        .filter(|r| {
            matches!(
                r,
                Err(PromotionError::Transition(TransitionError::Illegal { .. }))
            )
        })
        .count();
    assert_eq!(refused, WRITERS - 1, "{results:?}");
    let promoted = rig
        .ledger
        .entries()
        .unwrap()
        .iter()
        .filter(|e| e.event_type == EventType::Promoted && e.case_id == case)
        .count();
    assert_eq!(promoted, 1);
    assert!(rig.gate().audit().unwrap().is_clean());
}

// ------------------------------------------------------------------------------- the audit

#[test]
fn the_audit_finds_promotions_written_around_the_gate() {
    let rig = Rig::new();
    let gate = rig.gate();

    // One honest promotion.
    let honest = rig.triaged();
    rig.promote(
        &gate,
        honest,
        ActorRole::Recipient,
        &decided(base("2026"), override_rare()),
    )
    .unwrap();
    assert!(gate.audit().unwrap().is_clean());

    // 1. The low-level ledger tool: an entry and a commitment, no record behind it.
    let a = rig.triaged();
    rig.ledger
        .append(
            a,
            EventType::Promoted,
            ActorRole::Custodian,
            "00".repeat(32).parse().unwrap(),
        )
        .unwrap();
    // 2. A sealed payload that is not the gate's.
    let b = rig.triaged();
    append_with_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        b,
        EventType::Promoted,
        ActorRole::Custodian,
        &json!({"synthetic": true}),
    )
    .unwrap();
    // 3. A payload shaped like the gate's, with no decision behind its flags: a minor, no
    //    acknowledgement, no second approver.
    let c = rig.triaged();
    let tax = &rig.taxonomy;
    let record = rig
        .parse(&with(base("2026"), "affected_group", json!(["minor"])))
        .to_record(tax, CaseId::random().unwrap());
    append_with_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        c,
        EventType::Promoted,
        ActorRole::Recipient,
        &json!({
            "kind": "promoted_record", "v": 1,
            "transition": {"case_id": c.to_string(), "to": "promoted"},
            "record": record,
            "gate": {
                "k": 5, "proposer_role": "recipient",
                "checklist": {"public_matter": "no", "small_employer": "no", "unique_public_timing": "no"},
                "flags": [], "acknowledged": [], "overridden": [],
                "second_approval": {"status": "exception", "reason": "no_second_person_available"}
            }
        }),
    )
    .unwrap();
    // 4. `lifecycle transition` is closed, but an old ledger may hold a transition record.
    let d = rig.triaged();
    append_with_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        d,
        EventType::Promoted,
        ActorRole::Custodian,
        &nancy::lifecycle::transition_record(d, Some(State::Triaged), State::Promoted),
    )
    .unwrap();

    let report = gate.audit().unwrap();
    assert_eq!(report.promoted, 5);
    assert_eq!(report.valid, 1);
    assert!(!report.is_clean());
    let problem_of = |case: CaseId| {
        let seq = rig
            .ledger
            .entries()
            .unwrap()
            .iter()
            .find(|e| e.case_id == case && e.event_type == EventType::Promoted)
            .unwrap()
            .seq;
        report
            .problems
            .iter()
            .find(|p| p.seq == seq)
            .unwrap()
            .problem
            .clone()
    };
    assert!(matches!(problem_of(a), Problem::Unreadable(_)));
    assert!(matches!(problem_of(b), Problem::NotAGateRecord));
    match problem_of(c) {
        Problem::InconsistentGate(why) => {
            assert!(why.iter().any(|w| w.contains("minor")), "{why:?}");
        }
        other => panic!("expected an inconsistent gate section, got {other}"),
    }
    assert!(matches!(problem_of(d), Problem::NotAGateRecord));

    // Earlier records that cannot be read are not counted, which can only add flags.
    let e = rig.triaged();
    let evaluation = gate
        .check(e, ActorRole::Recipient, &rig.parse(&base("2026")))
        .unwrap();
    assert_eq!(evaluation.assessment.compared, 1);
    assert_eq!(evaluation.assessment.unreadable, 4);
}

#[test]
fn the_audit_does_not_believe_a_shred_that_destroyed_nothing() {
    // Patch 20, review finding R-03: `record_shredded` can be appended with the low-level ledger
    // tool. That used to take a promotion written around the gate out of the audit while its key
    // and ciphertext stayed on disk.
    let rig = Rig::new();
    let gate = rig.gate();
    let case = rig.triaged();
    let added = append_with_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        case,
        EventType::Promoted,
        ActorRole::Custodian,
        &json!({"synthetic": true}),
    )
    .unwrap();
    rig.ledger
        .append(
            case,
            EventType::RecordShredded,
            ActorRole::Custodian,
            added.entry.payload_commitment,
        )
        .unwrap();

    let report = gate.audit().unwrap();
    assert!(!report.is_clean());
    assert_eq!(report.problems[0].seq, added.entry.seq);
    assert_eq!(report.problems[0].problem, Problem::ShreddedButKeyPresent);

    // Finishing the job clears it.
    replay_shredded(&rig.ledger, &rig.keys, &rig.payloads).unwrap();
    let report = gate.audit().unwrap();
    assert!(report.is_clean(), "{:?}", report.problems);
    assert_eq!(report.shredded, 1);
}

#[test]
fn the_audit_reports_overrides_for_the_release_review() {
    let rig = Rig::new();
    let gate = rig.gate();
    let case = rig.triaged();
    rig.promote(
        &gate,
        case,
        ActorRole::Recipient,
        &decided(base("2026"), override_rare()),
    )
    .unwrap();
    let report = gate.audit().unwrap();
    assert_eq!(report.overrides.len(), 1);
    let note = &report.overrides[0];
    assert_eq!(note.proposer, ActorRole::Recipient);
    assert_eq!(note.second, Some(ActorRole::Custodian));
    assert_eq!(note.overridden, [Flag::RareCombination]);
}

#[test]
fn a_record_that_is_tampered_with_on_disk_is_not_read_and_not_counted() {
    let rig = Rig::new();
    let gate = rig.gate();
    let case = rig.triaged();
    let done = rig
        .promote(
            &gate,
            case,
            ActorRole::Recipient,
            &decided(base("2026"), override_rare()),
        )
        .unwrap();
    // `<case-id>.<seq>.enc`: the case's `reported` and `triaged` records have files of their own.
    let path = rig
        .dir
        .path()
        .join("payloads")
        .join(format!("{}.{}.enc", case, done.appended.entry.seq));
    assert!(path.is_file());
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&path, bytes).unwrap();
    let report = gate.audit().unwrap();
    assert!(matches!(report.problems[0].problem, Problem::Unreadable(_)));
    assert_eq!(report.problems[0].seq, done.appended.entry.seq);
}

// ------------------------------------------------------------- the decision, as a function

#[test]
fn check_decision_is_one_function_for_new_and_stored_decisions() {
    use nancy::promotion::Assessment;
    let none = Assessment {
        flags: vec![],
        k: 5,
        group_size: 9,
        compared: 8,
        unreadable: 0,
    };
    // Nothing raised: only the second approval (or the exception) is needed.
    let ok = Decision {
        second: Some(Second::NoSecondPersonAvailable),
        ..Decision::default()
    };
    assert!(check_decision(&none, ActorRole::Recipient, Some(&ok)).is_empty());
    assert_eq!(
        check_decision(&none, ActorRole::Recipient, None),
        [
            DecisionIssue::NoDecision,
            DecisionIssue::SecondApprovalNotStated
        ]
    );
    let all = Assessment {
        flags: Flag::ALL.to_vec(),
        ..none
    };
    let issues = check_decision(&all, ActorRole::Recipient, Some(&Decision::default()));
    for flag in Flag::ALL {
        let want = match flag.severity() {
            nancy::promotion::Severity::Blocked => DecisionIssue::MissingOverride(flag),
            nancy::promotion::Severity::Flagged => DecisionIssue::MissingAcknowledgement(flag),
        };
        assert!(issues.contains(&want), "{flag}");
    }
}
