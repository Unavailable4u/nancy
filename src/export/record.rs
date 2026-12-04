// SPDX-License-Identifier: AGPL-3.0-or-later
//! Building one OECD record from a public case and its sheet, and checking a record against the
//! local copy of the field list.
//!
//! The JSON layout is Nancy's own. It is keyed by the criterion ids of
//! `taxonomy/v0/crosswalk/targets/oecd.yaml`; no machine format published by the OECD was read.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};

use super::mapping::{Fill, Mapping};
use super::sheet::{filled, AiInvolvement, Choice, Sheet, Submitter};
use crate::cases::model::{Case, PartyRole};
use crate::cases::validate::{self as case_validate, is_http_url, is_partial_date};
use crate::ledger::canonical::canonical;
use crate::taxonomy::crosswalk::{self, Crosswalk, Element, Relation, TargetList};
use crate::taxonomy::loader::{load_dir as load_taxonomy, short_message, LoadedAxis};

/// The `format` of a record.
pub const RECORD_FORMAT: &str = "nancy-oecd-export";
/// The version of that layout.
pub const RECORD_VERSION: u64 = 1;

/// The adaptation notice the OECD terms ask for (`docs/crosswalks.md`).
pub const OECD_NOTICE: &str = "This is an adaptation of an original work by the OECD. The \
    opinions expressed and arguments employed in this adaptation should not be reported as \
    representing the official views of the OECD or of its Member countries.";

/// Everything read once and shared by every record.
pub struct Exporter {
    pub list: TargetList,
    pub mapping: Mapping,
    crosswalk: Crosswalk,
    axes: Vec<LoadedAxis>,
    taxonomy_version: String,
    cases: BTreeMap<String, Case>,
    export_dir: PathBuf,
}

fn read_yaml<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let text =
        fs::read_to_string(path).map_err(|err| format!("cannot read {}: {err}", path.display()))?;
    serde_saphyr::from_str(&text)
        .map_err(|err| format!("{}: {}", path.display(), short_message(&err.to_string())))
}

/// The SHA-256 of a record's canonical bytes. This is what a person approves.
pub fn digest(record: &Value) -> Result<String, String> {
    let bytes = canonical(record).map_err(|err| err.to_string())?;
    Ok(Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

impl Exporter {
    /// Load the taxonomy, crosswalk, mapping and cases. Refuses if any of them does not
    /// validate: an export is never made from an invalid set.
    pub fn load(taxonomy: &Path, cases: &Path, export_dir: &Path) -> Result<Exporter, Vec<String>> {
        let checked = crosswalk::check(taxonomy);
        if !checked.is_ok() {
            return Err(checked.issues.iter().map(ToString::to_string).collect());
        }
        let case_report = case_validate::validate_path(cases, taxonomy);
        if !case_report.is_ok() {
            return Err(case_report.issues.iter().map(ToString::to_string).collect());
        }
        let dir = taxonomy.join(crosswalk::CROSSWALK_DIR);
        let one = |err: String| vec![err];
        let list: TargetList =
            read_yaml(&dir.join(crosswalk::TARGETS_DIR).join("oecd.yaml")).map_err(one)?;
        let map: Crosswalk = read_yaml(&dir.join("oecd.yaml")).map_err(one)?;
        let mapping: Mapping = read_yaml(&export_dir.join("mapping.yaml")).map_err(one)?;
        let problems = mapping.check(&list);
        if !problems.is_empty() {
            return Err(problems);
        }
        let version = fs::read_to_string(taxonomy.join("VERSION"))
            .map_err(|err| vec![format!("cannot read the taxonomy VERSION: {err}")])?;
        Ok(Exporter {
            list,
            mapping,
            crosswalk: map,
            axes: load_taxonomy(taxonomy).axes,
            taxonomy_version: version.trim().to_string(),
            cases: case_report
                .cases
                .into_iter()
                .filter_map(|loaded| Some((loaded.case.slug.clone()?, loaded.case)))
                .collect(),
            export_dir: export_dir.to_path_buf(),
        })
    }

    /// The slugs of the public cases, sorted.
    pub fn slugs(&self) -> impl Iterator<Item = &str> {
        self.cases.keys().map(String::as_str)
    }

    pub fn sheet_path(&self, slug: &str) -> PathBuf {
        self.export_dir.join("records").join(format!("{slug}.yaml"))
    }

    /// Build the record of one case. `Err` lists everything that blocks the export.
    pub fn build(&self, slug: &str) -> Result<Value, Vec<String>> {
        let Some(case) = self.cases.get(slug) else {
            return Err(vec![format!(
                "`{slug}` is not a public case; only records in the public case set can be \
                 exported"
            )]);
        };
        let path = self.sheet_path(slug);
        let sheet: Sheet = if path.exists() {
            read_yaml(&path).map_err(|err| vec![err])?
        } else {
            Sheet::default()
        };
        let submitter_path = self.export_dir.join("submitter.yaml");
        let submitter: Submitter = if submitter_path.exists() {
            read_yaml(&submitter_path).map_err(|err| vec![err])?
        } else {
            Submitter::default()
        };
        let mut build = Build {
            exporter: self,
            case,
            sheet: &sheet,
            sheet_name: path.display().to_string(),
            submitter_name: submitter_path.display().to_string(),
            criteria: Map::new(),
            problems: Vec::new(),
        };
        if !path.exists() {
            build.problems.push(format!(
                "there is no export sheet: create {}",
                build.sheet_name
            ));
        } else if sheet.case.as_deref() != Some(slug) {
            build
                .problems
                .push(format!("{}: `case` must be `{slug}`", build.sheet_name));
        }
        build.fill_all(&submitter);
        if !build.problems.is_empty() {
            return Err(build.problems);
        }
        let record = json!({
            "format": RECORD_FORMAT,
            "format_version": RECORD_VERSION,
            "framework": {
                "id": self.list.id,
                "title": self.list.title,
                "licence": self.list.licence,
                "sources": self.list.sources,
                "list_retrieved": self.list.retrieved,
                "list_verification": if self.list.verification
                    == Some(crosswalk::Verification::Primary) { "primary" } else { "secondary" },
                "notice": OECD_NOTICE,
            },
            "nancy": { "case": slug, "taxonomy_version": self.taxonomy_version },
            "criteria": Value::Object(build.criteria),
        });
        let problems = validate_record(&record, &self.list);
        if problems.is_empty() {
            Ok(record)
        } else {
            Err(problems)
        }
    }

    fn element(&self, id: &str) -> Option<&Element> {
        self.list
            .elements
            .iter()
            .find(|e| e.id.as_deref() == Some(id))
    }

    /// The English label of a term, or its id if the taxonomy has none.
    fn label(&self, axis: &str, term: &str) -> String {
        self.axes
            .iter()
            .filter(|a| a.axis.id.as_deref() == Some(axis))
            .flat_map(|a| &a.axis.terms)
            .find(|t| t.id.as_deref() == Some(term))
            .and_then(|t| t.label.as_ref()?.en.clone())
            .unwrap_or_else(|| term.to_string())
    }

    /// The target ids the crosswalk gives for a Nancy item.
    fn targets(&self, from: &str) -> Vec<&str> {
        self.crosswalk
            .mappings
            .iter()
            .filter(|m| m.from.as_deref() == Some(from))
            .filter(|m| m.relation != Some(Relation::NoCounterpart))
            .flat_map(|m| m.to.iter().map(String::as_str))
            .collect()
    }
}

struct Build<'a> {
    exporter: &'a Exporter,
    case: &'a Case,
    sheet: &'a Sheet,
    sheet_name: String,
    submitter_name: String,
    criteria: Map<String, Value>,
    problems: Vec<String>,
}

impl Build<'_> {
    fn coded(&self, axis: &str) -> &[String] {
        self.case
            .coding
            .get(axis)
            .and_then(|entry| entry.values.as_deref())
            .unwrap_or_default()
    }

    fn put(&mut self, id: &str, value: Value) {
        if let Some(element) = self.exporter.element(id) {
            self.criteria.insert(
                id.to_string(),
                json!({
                    "name": element.name,
                    "mandatory": element.mandatory,
                    "value": value,
                }),
            );
        }
    }

    /// A criterion that cannot be filled. `how` says what a person has to do.
    fn block(&mut self, id: &str, how: &str) {
        let (name, mandatory) = match self.exporter.element(id) {
            Some(e) => (e.name.clone().unwrap_or_default(), e.mandatory),
            None => (String::new(), false),
        };
        let kind = if mandatory { "mandatory" } else { "optional" };
        self.problems.push(format!("{id} {name} ({kind}): {how}"));
    }

    fn text(&mut self, id: &str, value: Option<&str>, field: &str, required: bool) {
        match filled(value) {
            Some(text) => self.put(id, json!(text)),
            None if required => {
                let how = format!("not filled in; write `{field}` in {}", self.sheet_name);
                self.block(id, &how);
            }
            None => {}
        }
    }

    /// One value of a criterion that has a list, as `{id, name, specify?}`.
    fn choice(&mut self, id: &str, choice: &Choice, field: &str) -> Option<Value> {
        let element = self.exporter.element(id)?;
        let wanted = filled(choice.value.as_deref())?;
        let Some(found) = element
            .values
            .iter()
            .find(|v| v.id.as_deref() == Some(wanted))
        else {
            let known: Vec<&str> = element
                .values
                .iter()
                .filter_map(|v| v.id.as_deref())
                .collect();
            let how = format!(
                "`{wanted}` in `{field}` is not a value of this criterion; use one of: {}",
                known.join(", ")
            );
            self.block(id, &how);
            return None;
        };
        let mut out = json!({ "id": wanted, "name": found.name });
        match filled(choice.specify.as_deref()) {
            Some(text) => out["specify"] = json!(text),
            None if wanted == "other" => {
                let how = format!("`other` in `{field}` needs `specify`");
                self.block(id, &how);
                return None;
            }
            None => {}
        }
        Some(out)
    }

    fn choices(&mut self, id: &str, choices: &[Choice], field: &str) -> Vec<Value> {
        choices
            .iter()
            .filter_map(|choice| self.choice(id, choice, field))
            .collect()
    }

    fn fill_all(&mut self, submitter: &Submitter) {
        let exporter = self.exporter;
        for row in &exporter.mapping.rows {
            let id = row.element.as_str();
            let sheet = self.sheet;
            match row.fill {
                Fill::SheetTitle => self.text(id, sheet.title.as_deref(), "title", true),
                Fill::SheetDescription => {
                    self.text(id, sheet.description.as_deref(), "description", true);
                }
                Fill::SheetAiRelation => self.ai_relation(id),
                Fill::Submitter => self.submitter(id, submitter),
                Fill::SheetDate => match filled(sheet.date_first_known.as_deref()) {
                    Some(date) if is_partial_date(date) => self.put(id, json!(date)),
                    Some(_) => {
                        self.block(id, "`date_first_known` must be YYYY, YYYY-MM or YYYY-MM-DD")
                    }
                    None => {}
                },
                Fill::SheetCountries => self.countries(id),
                Fill::CaseSources => self.sources(id),
                Fill::SheetSystemName => {
                    self.text(id, sheet.ai_system_name.as_deref(), "ai_system_name", false);
                }
                Fill::SheetOrganisations => self.organisations(id),
                Fill::SheetSeverity => self.severity(id),
                Fill::SheetHarmTypes => {
                    let before = self.problems.len();
                    let values = self.choices(id, &sheet.harm_types, "harm_types");
                    if !values.is_empty() {
                        self.put(id, Value::Array(values));
                    } else if self.problems.len() == before {
                        let how =
                            format!("not filled in; choose `harm_types` in {}", self.sheet_name);
                        self.block(id, &how);
                    }
                }
                Fill::CrosswalkAffectedGroup => self.stakeholders(id),
                Fill::CaseRightAffected => self.rights(id),
                Fill::SheetActions => {
                    let values = self.choices(id, &sheet.actions_taken, "actions_taken");
                    if !values.is_empty() {
                        self.put(id, Value::Array(values));
                    }
                }
                Fill::NancyExtensions => self.additional(id),
                Fill::SheetOptional => {
                    let value = sheet.other_criteria.get(id).map(String::as_str);
                    self.text(id, value, "other_criteria", false);
                }
            }
        }
        let optional: BTreeSet<&str> = exporter
            .mapping
            .rows
            .iter()
            .filter(|row| row.fill == Fill::SheetOptional)
            .map(|row| row.element.as_str())
            .collect();
        for id in self.sheet.other_criteria.keys() {
            if !optional.contains(id.as_str()) {
                self.problems.push(format!(
                    "{}: `other_criteria.{id}` is not a criterion that takes free text",
                    self.sheet_name
                ));
            }
        }
    }

    fn ai_relation(&mut self, id: &str) {
        match self.sheet.ai_system_involved {
            Some(AiInvolvement::Involved) => {
                let value = self.sheet.ai_relation.as_deref();
                self.text(id, value, "ai_relation", true);
            }
            Some(_) => self.block(
                id,
                "the sheet does not say an AI system is involved, so this case is not reported \
                 as an AI incident",
            ),
            None => {
                let how = format!(
                    "not decided; set `ai_system_involved` (involved, not_involved or unclear) \
                     in {}",
                    self.sheet_name
                );
                self.block(id, &how);
            }
        }
    }

    fn submitter(&mut self, id: &str, submitter: &Submitter) {
        let organisation = filled(submitter.organisation.as_deref());
        let role = filled(submitter.role.as_deref());
        let (Some(organisation), Some(role)) = (organisation, role) else {
            let how = format!(
                "not filled in; write `organisation` and `role` of the exporting organisation \
                 in {}",
                self.submitter_name
            );
            self.block(id, &how);
            return;
        };
        let mut value = json!({ "organisation": organisation, "role": role });
        match filled(submitter.url.as_deref()) {
            Some(url) if is_http_url(url) => value["url"] = json!(url),
            Some(_) => self.block(id, "the submitter `url` is not an http(s) URL"),
            None => {}
        }
        self.put(id, value);
    }

    fn countries(&mut self, id: &str) {
        let countries = &self.sheet.countries;
        if countries.is_empty() {
            return;
        }
        let ok = countries
            .iter()
            .all(|c| c.len() == 2 && c.bytes().all(|b| b.is_ascii_uppercase()));
        if ok {
            self.put(id, json!(countries));
        } else {
            self.block(id, "`countries` takes two-letter codes such as CL");
        }
    }

    fn sources(&mut self, id: &str) {
        let sources: Vec<Value> = self
            .case
            .sources
            .iter()
            .map(|source| {
                let mut out = json!({
                    "title": source.title,
                    "url": source.url,
                    "retrieved": source.retrieved,
                    "kind": source.kind.map(|k| format!("{k:?}").to_lowercase()),
                });
                if let Some(Some(url)) = &source.archive_url {
                    out["archive_url"] = json!(url);
                }
                if let Some(Some(hash)) = &source.sha256 {
                    out["sha256"] = json!(hash);
                }
                out
            })
            .collect();
        if sources.is_empty() {
            self.block(id, "the case record has no sources");
        } else {
            self.put(id, Value::Array(sources));
        }
    }

    /// Only organisations the case record already names, so the sheet cannot add a person.
    fn organisations(&mut self, id: &str) {
        if self.sheet.organisations.is_empty() {
            return;
        }
        let allowed: BTreeSet<&str> = self
            .case
            .parties
            .iter()
            .filter(|p| matches!(p.role, Some(PartyRole::Respondent | PartyRole::Other)))
            .filter_map(|p| p.name.as_deref())
            .collect();
        if self
            .sheet
            .organisations
            .iter()
            .all(|name| allowed.contains(name.as_str()))
        {
            self.put(id, json!(self.sheet.organisations));
        } else {
            let how = format!(
                "`organisations` may only name these parties of the case: {}",
                allowed.into_iter().collect::<Vec<_>>().join(", ")
            );
            self.block(id, &how);
        }
    }

    /// The person picks the severity; the case's harm status limits what can be picked.
    fn severity(&mut self, id: &str) {
        let prefix = format!("{id}/");
        let mut allowed: BTreeSet<&str> = self
            .coded("harm_status")
            .iter()
            .flat_map(|value| self.exporter.targets(&format!("harm_status.{value}")))
            .filter_map(|target| target.strip_prefix(prefix.as_str()))
            .collect();
        allowed.insert("other");
        let allowed_text = allowed.iter().copied().collect::<Vec<_>>().join(", ");

        let choice = self.sheet.severity.clone().unwrap_or_default();
        let Some(wanted) = filled(choice.value.as_deref()) else {
            let how = format!(
                "not filled in; choose `severity.value` in {} from: {allowed_text}",
                self.sheet_name
            );
            self.block(id, &how);
            return;
        };
        if !allowed.contains(wanted) {
            let how = format!(
                "`{wanted}` does not fit the case's harm status; choose from: {allowed_text}"
            );
            self.block(id, &how);
            return;
        }
        if let Some(value) = self.choice(id, &choice, "severity") {
            self.put(id, value);
        }
    }

    fn stakeholders(&mut self, id: &str) {
        let Some(element) = self.exporter.element(id) else {
            return;
        };
        let prefix = format!("{id}/");
        let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for group in self.coded("affected_group") {
            let targets: Vec<&str> = self
                .exporter
                .targets(&format!("affected_group.{group}"))
                .into_iter()
                .filter_map(|target| target.strip_prefix(prefix.as_str()))
                .collect();
            let label = self.exporter.label("affected_group", group);
            if targets.is_empty() {
                found.entry("other".into()).or_default().push(label);
            } else {
                for target in targets {
                    found.entry(target.into()).or_default().push(label.clone());
                }
            }
        }
        let values: Vec<Value> = element
            .values
            .iter()
            .filter_map(|value| {
                let value_id = value.id.as_deref()?;
                let labels = found.get(value_id)?;
                let mut out = json!({ "id": value_id, "name": value.name });
                if value_id == "other" {
                    out["specify"] = json!(labels.join("; "));
                }
                Some(out)
            })
            .collect();
        if !values.is_empty() {
            self.put(id, Value::Array(values));
        }
    }

    fn rights(&mut self, id: &str) {
        let labels: Vec<String> = self
            .coded("right_affected")
            .iter()
            .map(|term| self.exporter.label("right_affected", term))
            .collect();
        if labels.is_empty() {
            return;
        }
        let entry = self.case.coding.get("right_affected");
        let mut value = json!({
            "nancy_categories": labels,
            "meaning": "Categories coded from the cited sources. Not a finding that a right was \
                        violated.",
        });
        if let Some(note) = entry.and_then(|e| e.note.as_deref()) {
            value["coding_note"] = json!(note);
        }
        self.put(id, value);
    }

    /// One axis of the case coding with its caveats, so that none is lost on the way out.
    fn coding_of(&self, axis: &str) -> Option<Value> {
        let entry = self.case.coding.get(axis)?;
        let values: Vec<Value> = self
            .coded(axis)
            .iter()
            .map(|term| json!({ "id": term, "label": self.exporter.label(axis, term) }))
            .collect();
        let mut out = json!({ "values": values });
        if let Some(confidence) = entry.confidence {
            out["confidence"] = json!(format!("{confidence:?}").to_lowercase());
        }
        if entry.single_source == Some(true) {
            out["single_source"] = json!(true);
        }
        if let Some(note) = &entry.note {
            out["note"] = json!(note);
        }
        Some(out)
    }

    fn additional(&mut self, id: &str) {
        let extensions: BTreeSet<&str> = self
            .exporter
            .crosswalk
            .extensions
            .iter()
            .filter_map(|e| e.field.as_deref())
            .collect();
        let mut extension_fields = Map::new();
        let mut other_coding = Map::new();
        for axis in self.case.coding.keys() {
            if let Some(coding) = self.coding_of(axis) {
                if extensions.contains(axis.as_str()) {
                    extension_fields.insert(axis.clone(), coding);
                } else {
                    other_coding.insert(axis.clone(), coding);
                }
            }
        }
        let mut value = json!({
            "nancy_extension_fields": extension_fields,
            "nancy_coding_behind_other_criteria": other_coding,
            "information_level": self
                .case
                .information_level
                .map(|level| format!("{level:?}").to_lowercase()),
            "remedy_sought": self.case.remedy_sought,
            "remedy_outcome": self.case.remedy_outcome,
            "open_questions": self.case.open_questions,
        });
        if let Some(note) = filled(self.sheet.additional_information.as_deref()) {
            value["note_from_exporter"] = json!(note);
        }
        self.put(id, value);
    }
}

/// An empty value: nothing a reader could use.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Array(items) => items.is_empty() || items.iter().any(is_empty),
        Value::Object(map) => map.is_empty(),
        _ => false,
    }
}

/// Check a record against the field list: known criteria only, every mandatory one present, no
/// empty value, and listed values only. Empty means it passes.
///
/// This checks the shape against the **local copy** of the list. It cannot say that the copy is
/// current, that the OECD would accept the record, or that any value is right.
pub fn validate_record(record: &Value, list: &TargetList) -> Vec<String> {
    let mut problems = Vec::new();
    if record.get("format").and_then(Value::as_str) != Some(RECORD_FORMAT)
        || record.get("format_version").and_then(Value::as_u64) != Some(RECORD_VERSION)
    {
        problems.push(format!(
            "not a {RECORD_FORMAT} record of version {RECORD_VERSION}"
        ));
    }
    let Some(criteria) = record.get("criteria").and_then(Value::as_object) else {
        problems.push("there is no `criteria` object".to_string());
        return problems;
    };
    for id in criteria.keys() {
        if !list.elements.iter().any(|e| e.id.as_deref() == Some(id)) {
            problems.push(format!("{id}: not a criterion of the field list"));
        }
    }
    for element in &list.elements {
        let Some(id) = element.id.as_deref() else {
            continue;
        };
        let Some(criterion) = criteria.get(id) else {
            if element.mandatory {
                problems.push(format!("{id}: mandatory criterion is missing"));
            }
            continue;
        };
        let value = criterion.get("value").unwrap_or(&Value::Null);
        if is_empty(value) {
            problems.push(format!("{id}: value is empty"));
            continue;
        }
        if element.values.is_empty() {
            continue;
        }
        let items: Vec<&Value> = match value {
            Value::Array(items) => items.iter().collect(),
            single => vec![single],
        };
        for item in items {
            let chosen = item.get("id").and_then(Value::as_str);
            if !element.values.iter().any(|v| v.id.as_deref() == chosen) {
                problems.push(format!("{id}: value is not on the criterion's list"));
            } else if chosen == Some("other")
                && item
                    .get("specify")
                    .and_then(Value::as_str)
                    .is_none_or(|text| text.trim().is_empty())
            {
                problems.push(format!("{id}: `other` needs `specify`"));
            }
        }
    }
    problems
}
