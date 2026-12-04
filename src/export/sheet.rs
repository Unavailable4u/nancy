// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a person writes for an export, because the case record does not hold it.
//!
//! A `null`, an empty string and a string starting with `TODO` all mean "not filled in".

use std::collections::BTreeMap;

use serde::Deserialize;

/// Whether an AI system is involved. Only [`AiInvolvement::Involved`] can be exported: the
/// framework reports AI incidents, and a mental or biometric privacy case need not be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiInvolvement {
    Involved,
    NotInvolved,
    Unclear,
}

/// A value from one of the framework's lists.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    pub value: Option<String>,
    /// Required with `other`.
    pub specify: Option<String>,
}

/// `export/oecd/records/<slug>.yaml`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sheet {
    pub case: Option<String>,
    pub ai_system_involved: Option<AiInvolvement>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub ai_relation: Option<String>,
    pub severity: Option<Choice>,
    #[serde(default)]
    pub harm_types: Vec<Choice>,
    /// `YYYY`, `YYYY-MM` or `YYYY-MM-DD`.
    pub date_first_known: Option<String>,
    /// ISO 3166-1 alpha-2 codes of where the incident occurred.
    #[serde(default)]
    pub countries: Vec<String>,
    pub ai_system_name: Option<String>,
    /// Names of organisations that are already parties of the case.
    #[serde(default)]
    pub organisations: Vec<String>,
    #[serde(default)]
    pub actions_taken: Vec<Choice>,
    /// Free text for criteria the mapping marks `sheet_optional`, keyed by criterion id.
    #[serde(default)]
    pub other_criteria: BTreeMap<String, String>,
    pub additional_information: Option<String>,
}

/// `export/oecd/submitter.yaml`: the exporting organisation. Never anything about a reporter.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submitter {
    pub organisation: Option<String>,
    pub role: Option<String>,
    pub url: Option<String>,
}

/// The text of a field, if it is filled in.
pub fn filled(value: Option<&str>) -> Option<&str> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty() && !text.starts_with("TODO"))
}
