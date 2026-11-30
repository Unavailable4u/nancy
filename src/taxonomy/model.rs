// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data model for taxonomy axis files (`taxonomy/v0/axes/*.yaml`).
//!
//! Two deliberate choices make validation errors readable:
//!
//! * Every struct uses `#[serde(deny_unknown_fields)]`, so a mistyped key such as `defintion`
//!   is a hard error with a line and column, never a silently ignored field.
//! * Required values are `Option`s here, and [`super::validate`] reports the ones that are
//!   missing as `axis.term: problem`. If they were plain fields, a missing Spanish label would
//!   surface as an anonymous parse error with no hint about which term is at fault.
//!
//! The JSON Schema in `taxonomy/schema/axis.schema.json` describes the same shape. A test keeps
//! the two in agreement.

use std::collections::BTreeMap;

use serde::de::IgnoredAny;
use serde::Deserialize;

/// Text in both project languages. Either side may be absent in the file; the validator
/// reports that.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bilingual {
    pub en: Option<String>,
    pub es: Option<String>,
}

/// Editorial state of a term's content.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Draft,
    Reviewed,
}

/// Whether a native Spanish reviewer has signed off the Spanish text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EsReview {
    Pending,
    Done,
}

/// One value on an axis, for example `harm_type.reidentification`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Term {
    /// Stable snake_case identifier. Never reused and never deleted after release.
    pub id: Option<String>,
    pub label: Option<Bilingual>,
    pub definition: Option<Bilingual>,
    pub status: Option<Status>,
    pub es_review: Option<EsReview>,
    /// URLs, `doi:10.xxxx/...` identifiers, or the literal `authors' judgement`.
    #[serde(default)]
    pub sources: Vec<String>,
    /// Terms are retired, never deleted. A deprecated term must name its replacement.
    #[serde(default)]
    pub deprecated: bool,
    pub replaced_by: Option<String>,
    /// Placeholder for mappings to external standards, filled in by a later patch. The contents
    /// are not interpreted yet.
    pub crosswalk: Option<BTreeMap<String, IgnoredAny>>,
}

/// One axis of the taxonomy. One YAML file holds exactly one axis.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Axis {
    /// Must equal the file name without `.yaml`.
    pub id: Option<String>,
    pub label: Option<Bilingual>,
    pub description: Option<Bilingual>,
    /// Review state of the axis's own Spanish label and description.
    pub es_review: Option<EsReview>,
    #[serde(default)]
    pub terms: Vec<Term>,
}
