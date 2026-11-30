// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data model for case files (`cases/public/*.yaml`).
//!
//! As in the taxonomy model, every struct denies unknown fields, and required values are
//! `Option`s so that [`super::validate`] can report a missing value as `case.field: problem`
//! instead of an anonymous parse error. `sha256` and `archive_url` are `Option<Option<_>>`: the
//! outer layer says whether the key is present (it must be), the inner one whether a value has
//! been captured yet (`null` is allowed and means "not yet").
//!
//! `schemas/case.schema.json` describes the same shape. A test keeps the two in agreement.

use std::collections::BTreeMap;

use serde::{Deserialize, Deserializer};

/// How much the public record lets us say about a case.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InformationLevel {
    /// At least one identifier from the record and enough material to code the axes.
    Adequate,
    /// Little or no primary material. The case must list what is still open.
    Limited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IdentifierKind {
    Rol,
    FirstInstanceRol,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartyRole {
    Claimant,
    Respondent,
    Authority,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    High,
    Medium,
    Low,
}

/// What a source is. `Court`, `Official` and `Company` are primary: they are the body or the
/// company speaking for itself. `Ngo`, `Academic` and `News` are secondary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    Court,
    Official,
    Company,
    Ngo,
    Academic,
    News,
}

impl SourceKind {
    pub fn is_primary(self) -> bool {
        matches!(self, Self::Court | Self::Official | Self::Company)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Identifier {
    #[serde(rename = "type")]
    pub kind: Option<IdentifierKind>,
    pub value: Option<String>,
    /// Id of an entry in `sources`.
    pub source: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OtherDate {
    pub label: Option<String>,
    pub date: Option<String>,
    pub source: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dates {
    /// `YYYY`, `YYYY-MM`, `YYYY-MM-DD` or `unknown`.
    pub filed: Option<String>,
    pub decided: Option<String>,
    #[serde(default)]
    pub other: Vec<OtherDate>,
}

/// An organisation or authority in the case. Natural persons are not recorded.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Party {
    pub name: Option<String>,
    pub role: Option<PartyRole>,
}

/// Where in a source a coded value comes from.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Evidence {
    pub source: Option<String>,
    /// A page, considerando or heading. Not a quotation.
    pub location: Option<String>,
    /// An optional short phrase (at most [`crate::cases::validate::MAX_PHRASE_WORDS`] words).
    pub phrase: Option<String>,
}

/// The coding of one taxonomy axis.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CodingEntry {
    /// Term ids from the axis. Empty only when the record is silent and `note` says so.
    pub values: Option<Vec<String>>,
    pub confidence: Option<Confidence>,
    #[serde(default)]
    pub evidence: Vec<Evidence>,
    /// Must be `true` when the only evidence is one secondary source.
    pub single_source: Option<bool>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub id: Option<String>,
    pub title: Option<String>,
    pub kind: Option<SourceKind>,
    pub url: Option<String>,
    /// Date the page was read, `YYYY-MM-DD`.
    pub retrieved: Option<String>,
    /// SHA-256 (64 lowercase hex characters) of the bytes retrieved, or `null` if not captured.
    #[serde(default, deserialize_with = "present")]
    pub sha256: Option<Option<String>>,
    /// A web-archive snapshot of the page, or `null` if none exists yet.
    #[serde(default, deserialize_with = "present")]
    pub archive_url: Option<Option<String>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    /// Kebab-case id. Must equal the file name without `.yaml`.
    pub slug: Option<String>,
    pub title: Option<String>,
    /// ISO 3166-1 alpha-2 code, for example `CL`.
    pub jurisdiction: Option<String>,
    pub court_or_body: Option<String>,
    pub information_level: Option<InformationLevel>,
    #[serde(default)]
    pub identifiers: Vec<Identifier>,
    pub dates: Option<Dates>,
    #[serde(default)]
    pub parties: Vec<Party>,
    /// Keyed by taxonomy axis id.
    #[serde(default)]
    pub coding: BTreeMap<String, CodingEntry>,
    pub remedy_sought: Option<String>,
    pub remedy_outcome: Option<String>,
    #[serde(default)]
    pub open_questions: Vec<String>,
    #[serde(default)]
    pub sources: Vec<Source>,
}

/// Distinguish "key absent" (`None`) from "key present, maybe null" (`Some(..)`).
fn present<'de, D, T>(deserializer: D) -> Result<Option<Option<T>>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(deserializer).map(Some)
}
