// SPDX-License-Identifier: AGPL-3.0-or-later
//! The promotion form (Patch 13): what a recipient fills in, and what becomes a record.
//!
//! The recipient chooses **taxonomy values and a coarse period, nothing else**. There is no field
//! that takes text, so there is nowhere to type a name, a contact or a sentence (red lines 1 and
//! 10). The form also carries two things that are not part of the record: the recipient's answers
//! to the questions no taxonomy field can answer ([`Checklist`]), and the decision about the risks
//! ([`Decision`]).
//!
//! Parsing is strict. An unknown field, a value that is not an active taxonomy term, a repeated
//! value and a missing field are all refused, and every problem is reported together. **No error
//! quotes anything the person typed**: a message names the field and the rule, and lists the
//! allowed values, so a name typed into the wrong place is never echoed to a terminal or a log
//! (red line 11).
//!
//! [`validate_record`] checks a finished record against the same rules as the generated incident
//! schema (`schema/incident.schema.json`, Patch 05). It is a second, hand-written reading of that
//! schema, and a test keeps it and the real schema in agreement.

use std::collections::BTreeSet;
use std::fmt;

use serde_json::{json, Map, Value};

use super::risk::Flag;
use crate::ledger::{ActorRole, CaseId};
use crate::taxonomy::build::{CompiledTaxonomy, FIXED_FIELDS};

/// The questions the recipient answers because no taxonomy field can: the form's `checklist`.
pub const CHECKLIST_FIELDS: [&str; 3] = ["public_matter", "small_employer", "unique_public_timing"];

/// The only reason a record may go ahead without a second approver, and only when no flag needs
/// one ([`Flag::requires_second_approver`]).
pub const NO_SECOND_PERSON: &str = "no_second_person_available";

/// The recipient's answers to the questions the schema cannot hold. `true` means yes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Checklist {
    /// Is the matter in a public record, a filing or the press? Did the reporter say they will go
    /// to the press or to court? Is a single litigant named? (RC-1)
    pub public_matter: bool,
    /// Is the employer small, or does the monitoring run at a single workplace? (RC-2)
    pub small_employer: bool,
    /// Does the timing match a public date: a breach notice, a policy change, a hearing? (RC-5)
    pub unique_public_timing: bool,
}

/// Who approved. A role, never a name; the role-to-person list is kept outside Nancy.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Second {
    /// A second person, in this role, approved.
    Approver(ActorRole),
    /// No second person is available. Allowed only when no flag needs one, and recorded as an
    /// exception.
    NoSecondPersonAvailable,
}

/// The decision about the risks. Held in the form, not on the command line, so that nothing about
/// a record reaches the shell history.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Decision {
    /// Flags the recipient confirms they checked ([`super::risk::Severity::Flagged`] ones).
    pub acknowledged: BTreeSet<Flag>,
    /// Blocked flags the recipient overrides ([`super::risk::Severity::Blocked`] ones).
    pub overrides: BTreeSet<Flag>,
    /// Who approved, or the exception. `None` means the form does not say.
    pub second: Option<Second>,
}

/// One thing wrong with a form. `field` is a name the form defines, never text the person typed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormIssue {
    pub field: String,
    pub message: String,
}

impl FormIssue {
    fn new(field: impl Into<String>, message: impl Into<String>) -> FormIssue {
        FormIssue {
            field: field.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for FormIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.field, self.message)
    }
}

/// Every problem found in a form.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormError {
    pub issues: Vec<FormIssue>,
}

impl fmt::Display for FormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the form is not valid")?;
        for issue in &self.issues {
            write!(f, "\n  {issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for FormError {}

/// A validated form. Holds record content, so it has no `Debug` of its own.
#[derive(Clone, PartialEq, Eq)]
pub struct Form {
    pub occurred_period: String,
    /// One entry per taxonomy axis, in the taxonomy's axis order; each list in term order.
    pub axes: Vec<(String, Vec<String>)>,
    pub checklist: Checklist,
    pub decision: Option<Decision>,
}

impl fmt::Debug for Form {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Form(..)")
    }
}

impl Form {
    /// The terms chosen on an axis. An axis the taxonomy does not have gives an empty list.
    pub fn terms(&self, axis: &str) -> &[String] {
        self.axes
            .iter()
            .find(|(id, _)| id == axis)
            .map_or(&[], |(_, terms)| terms.as_slice())
    }

    /// Read a form from JSON, against `taxonomy`. Reports every problem, not only the first.
    pub fn parse(taxonomy: &CompiledTaxonomy, value: &Value) -> Result<Form, FormError> {
        let mut issues = Vec::new();
        let Some(object) = value.as_object() else {
            return Err(FormError {
                issues: vec![FormIssue::new("form", "must be a JSON object")],
            });
        };

        let mut allowed: Vec<&str> = vec!["occurred_period"];
        allowed.extend(taxonomy.axes.iter().map(|axis| axis.id.as_str()));
        allowed.extend(["checklist", "decision"]);
        let unknown = object
            .keys()
            .filter(|key| !allowed.contains(&key.as_str()))
            .count();
        if unknown > 0 {
            // The count and the allowed names; never the offending key.
            issues.push(FormIssue::new(
                "form",
                format!(
                    "{unknown} field(s) are not part of the form (record_id and taxonomy_version \
                     are added by Nancy, not typed); the form takes only: {}",
                    allowed.join(", ")
                ),
            ));
        }

        let occurred_period = match object.get("occurred_period") {
            None => {
                issues.push(FormIssue::new("occurred_period", "is missing"));
                String::new()
            }
            Some(Value::String(text)) if is_period(text) => text.clone(),
            Some(_) => {
                issues.push(FormIssue::new(
                    "occurred_period",
                    "must be a year (2026) or a year and month (2026-03), never a day",
                ));
                String::new()
            }
        };

        let mut axes = Vec::with_capacity(taxonomy.axes.len());
        for axis in &taxonomy.axes {
            let ids: Vec<&str> = axis.active_terms().map(|term| term.id.as_str()).collect();
            let terms = match object.get(&axis.id) {
                None => {
                    issues.push(FormIssue::new(
                        &axis.id,
                        "is missing (use an empty list if the record does not say)",
                    ));
                    Vec::new()
                }
                Some(Value::Array(items)) => read_terms(&axis.id, items, &ids, &mut issues),
                Some(_) => {
                    issues.push(FormIssue::new(&axis.id, "must be a list of term ids"));
                    Vec::new()
                }
            };
            axes.push((axis.id.clone(), terms));
        }

        let checklist = read_checklist(object.get("checklist"), &mut issues);
        let decision = match object.get("decision") {
            None | Some(Value::Null) => None,
            Some(other) => read_decision(other, &mut issues),
        };

        if !issues.is_empty() {
            return Err(FormError { issues });
        }
        Ok(Form {
            occurred_period,
            axes,
            checklist: checklist.unwrap_or(Checklist {
                public_matter: false,
                small_employer: false,
                unique_public_timing: false,
            }),
            decision,
        })
    }

    /// The de-identified record: exactly the fields of the incident schema. `record_id` is the
    /// random identifier given here, never one derived from anything (red line 9).
    pub fn to_record(&self, taxonomy: &CompiledTaxonomy, record_id: CaseId) -> Value {
        let mut object = Map::new();
        object.insert("taxonomy_version".into(), json!(taxonomy.version));
        object.insert("record_id".into(), json!(record_id.to_string()));
        object.insert("occurred_period".into(), json!(self.occurred_period));
        for (axis, terms) in &self.axes {
            object.insert(axis.clone(), json!(terms));
        }
        Value::Object(object)
    }
}

/// Read a list of term ids against the allowed ones. Returns them in the taxonomy's order.
fn read_terms(
    field: &str,
    items: &[Value],
    allowed: &[&str],
    issues: &mut Vec<FormIssue>,
) -> Vec<String> {
    let mut chosen: Vec<&str> = Vec::new();
    let mut bad_type = 0;
    let mut not_allowed = 0;
    let mut repeated = 0;
    for item in items {
        match item.as_str() {
            None => bad_type += 1,
            Some(id) if !allowed.contains(&id) => not_allowed += 1,
            Some(id) if chosen.contains(&id) => repeated += 1,
            Some(id) => chosen.push(id),
        }
    }
    if bad_type > 0 {
        issues.push(FormIssue::new(
            field,
            format!("{bad_type} item(s) are not text; every item is a term id"),
        ));
    }
    if not_allowed > 0 {
        issues.push(FormIssue::new(
            field,
            format!(
                "{not_allowed} item(s) are not an active term of this axis; allowed: {}",
                allowed.join(", ")
            ),
        ));
    }
    if repeated > 0 {
        issues.push(FormIssue::new(
            field,
            format!("{repeated} item(s) repeat a term; each term appears once"),
        ));
    }
    allowed
        .iter()
        .filter(|id| chosen.contains(id))
        .map(|id| (*id).to_string())
        .collect()
}

fn read_checklist(value: Option<&Value>, issues: &mut Vec<FormIssue>) -> Option<Checklist> {
    let Some(value) = value else {
        issues.push(FormIssue::new(
            "checklist",
            format!(
                "is missing: answer every question with \"yes\" or \"no\" ({})",
                CHECKLIST_FIELDS.join(", ")
            ),
        ));
        return None;
    };
    let Some(object) = value.as_object() else {
        issues.push(FormIssue::new("checklist", "must be an object"));
        return None;
    };
    if object
        .keys()
        .any(|key| !CHECKLIST_FIELDS.contains(&key.as_str()))
    {
        issues.push(FormIssue::new(
            "checklist",
            format!("takes only: {}", CHECKLIST_FIELDS.join(", ")),
        ));
    }
    let mut answers = [false; 3];
    let mut complete = true;
    for (index, name) in CHECKLIST_FIELDS.into_iter().enumerate() {
        match object.get(name).and_then(Value::as_str) {
            Some("yes") => answers[index] = true,
            Some("no") => {}
            _ => {
                complete = false;
                issues.push(FormIssue::new(
                    format!("checklist.{name}"),
                    "must be answered \"yes\" or \"no\"; an unanswered question is not \"no\"",
                ));
            }
        }
    }
    complete.then_some(Checklist {
        public_matter: answers[0],
        small_employer: answers[1],
        unique_public_timing: answers[2],
    })
}

fn read_decision(value: &Value, issues: &mut Vec<FormIssue>) -> Option<Decision> {
    let Some(object) = value.as_object() else {
        issues.push(FormIssue::new("decision", "must be an object"));
        return None;
    };
    const KEYS: [&str; 3] = ["acknowledged", "overrides", "second_approval"];
    if object.keys().any(|key| !KEYS.contains(&key.as_str())) {
        issues.push(FormIssue::new(
            "decision",
            format!("takes only: {}", KEYS.join(", ")),
        ));
    }
    let acknowledged = read_flags("decision.acknowledged", object.get("acknowledged"), issues);
    let overrides = read_flags("decision.overrides", object.get("overrides"), issues);
    let second = match object.get("second_approval") {
        None | Some(Value::Null) => None,
        Some(other) => read_second(other, issues),
    };
    Some(Decision {
        acknowledged,
        overrides,
        second,
    })
}

fn read_flags(field: &str, value: Option<&Value>, issues: &mut Vec<FormIssue>) -> BTreeSet<Flag> {
    let mut out = BTreeSet::new();
    let items = match value {
        None | Some(Value::Null) => return out,
        Some(Value::Array(items)) => items,
        Some(_) => {
            issues.push(FormIssue::new(field, "must be a list of flag codes"));
            return out;
        }
    };
    let (mut unknown, mut repeated) = (0, 0);
    for item in items {
        match item.as_str().and_then(Flag::from_code) {
            None => unknown += 1,
            Some(flag) => {
                if !out.insert(flag) {
                    repeated += 1;
                }
            }
        }
    }
    if unknown > 0 {
        let codes: Vec<&str> = Flag::ALL.iter().map(|flag| flag.code()).collect();
        issues.push(FormIssue::new(
            field,
            format!(
                "{unknown} item(s) are not a flag code; the codes are: {}",
                codes.join(", ")
            ),
        ));
    }
    if repeated > 0 {
        issues.push(FormIssue::new(field, "a flag code is listed twice"));
    }
    out
}

fn read_second(value: &Value, issues: &mut Vec<FormIssue>) -> Option<Second> {
    let field = "decision.second_approval";
    let roles: Vec<&str> = ActorRole::ALL.iter().map(|role| role.as_str()).collect();
    let shape = format!(
        "must be {{\"role\": <one of: {}>}} or {{\"exception\": \"{NO_SECOND_PERSON}\"}}",
        roles.join(", ")
    );
    let Some(object) = value.as_object().filter(|object| object.len() == 1) else {
        issues.push(FormIssue::new(field, shape));
        return None;
    };
    if let Some(role) = object.get("role") {
        return match role
            .as_str()
            .and_then(|text| text.parse::<ActorRole>().ok())
        {
            Some(role) => Some(Second::Approver(role)),
            None => {
                issues.push(FormIssue::new(field, shape));
                None
            }
        };
    }
    if object.get("exception").and_then(Value::as_str) == Some(NO_SECOND_PERSON) {
        return Some(Second::NoSecondPersonAvailable);
    }
    issues.push(FormIssue::new(field, shape));
    None
}

/// `^(19|20)[0-9]{2}(-(0[1-9]|1[0-2]))?$`, the schema's pattern for `occurred_period`.
pub fn is_period(text: &str) -> bool {
    let bytes = text.as_bytes();
    let year = |part: &[u8]| {
        part.len() == 4
            && (part.starts_with(b"19") || part.starts_with(b"20"))
            && part.iter().all(u8::is_ascii_digit)
    };
    match bytes.len() {
        4 => year(bytes),
        7 => {
            year(&bytes[..4])
                && bytes[4] == b'-'
                && matches!(&bytes[5..], [b'0', b'1'..=b'9'] | [b'1', b'0'..=b'2'])
        }
        _ => false,
    }
}

/// Check a record against the rules of the generated incident schema: exactly the schema's
/// fields, `taxonomy_version` equal to the taxonomy's, `record_id` a random-looking UUID version
/// 4, `occurred_period` a year or a year and month, and every axis a list of distinct active
/// term ids. Returns every problem; an empty list means the record is valid. Messages name the
/// field and never quote a value.
pub fn validate_record(taxonomy: &CompiledTaxonomy, record: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Some(object) = record.as_object() else {
        return vec!["record: must be an object".to_string()];
    };

    let mut known: Vec<&str> = FIXED_FIELDS.to_vec();
    known.extend(taxonomy.axes.iter().map(|axis| axis.id.as_str()));
    let extra = object
        .keys()
        .filter(|key| !known.contains(&key.as_str()))
        .count();
    if extra > 0 {
        problems.push(format!("record: {extra} field(s) the schema does not have"));
    }

    match object.get("taxonomy_version").and_then(Value::as_str) {
        Some(version) if version == taxonomy.version => {}
        Some(_) => problems.push(format!(
            "taxonomy_version: is not {} (validate a record against the taxonomy it was made with)",
            taxonomy.version
        )),
        None => problems.push("taxonomy_version: is missing or not text".to_string()),
    }
    match object.get("record_id").and_then(Value::as_str) {
        Some(id) if id.parse::<CaseId>().is_ok() => {}
        _ => problems.push("record_id: is missing or not a lowercase UUID version 4".to_string()),
    }
    match object.get("occurred_period").and_then(Value::as_str) {
        Some(period) if is_period(period) => {}
        _ => problems.push("occurred_period: is missing, or not a year or a year and month".into()),
    }
    for axis in &taxonomy.axes {
        let allowed: Vec<&str> = axis.active_terms().map(|term| term.id.as_str()).collect();
        let Some(Value::Array(items)) = object.get(&axis.id) else {
            problems.push(format!("{}: is missing or not a list", axis.id));
            continue;
        };
        let mut seen: Vec<&str> = Vec::new();
        for item in items {
            match item.as_str() {
                Some(id) if allowed.contains(&id) && !seen.contains(&id) => seen.push(id),
                _ => {
                    problems.push(format!(
                        "{}: has an item that is not an active term, or repeats one",
                        axis.id
                    ));
                    break;
                }
            }
        }
    }
    problems
}

/// An empty form to fill in. Every question is `null`, so a form that is not filled in is
/// refused instead of being read as "no".
pub fn template(taxonomy: &CompiledTaxonomy) -> Value {
    let mut object = Map::new();
    object.insert("occurred_period".into(), Value::Null);
    for axis in &taxonomy.axes {
        object.insert(axis.id.clone(), json!([]));
    }
    object.insert(
        "checklist".into(),
        json!({
            "public_matter": null,
            "small_employer": null,
            "unique_public_timing": null
        }),
    );
    object.insert(
        "decision".into(),
        json!({
            "acknowledged": [],
            "overrides": [],
            "second_approval": null
        }),
    );
    Value::Object(object)
}

/// The allowed values of every axis, for the help text printed beside the template.
pub fn allowed_values(taxonomy: &CompiledTaxonomy) -> Vec<(String, Vec<String>)> {
    taxonomy
        .axes
        .iter()
        .map(|axis| {
            (
                axis.id.clone(),
                axis.active_terms().map(|term| term.id.clone()).collect(),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periods_match_the_schema_pattern() {
        for good in [
            "1999", "2026", "2026-01", "2026-09", "2026-10", "2026-12", "2099-12",
        ] {
            assert!(is_period(good), "{good}");
        }
        for bad in [
            "",
            "26",
            "2026-",
            "2026-0",
            "2026-13",
            "2026-00",
            "2026-1",
            "2026-03-04",
            "2026-3",
            "1899",
            "2100",
            "abcd",
            "2026 ",
            " 2026",
            "2026\n",
            "20266",
            "２０２６",
            "2026-1２",
            "+2026",
            "2026/03",
        ] {
            assert!(!is_period(bad), "{bad:?}");
        }
    }

    #[test]
    fn a_form_that_is_not_an_object_is_refused() {
        let taxonomy = test_taxonomy();
        for value in [json!(null), json!([]), json!("text"), json!(3)] {
            let err = Form::parse(&taxonomy, &value).unwrap_err();
            assert_eq!(err.issues.len(), 1);
        }
    }

    pub(super) fn test_taxonomy() -> CompiledTaxonomy {
        crate::taxonomy::build::compile(std::path::Path::new(crate::taxonomy::DEFAULT_PATH))
            .expect("the shipped taxonomy compiles")
    }
}
