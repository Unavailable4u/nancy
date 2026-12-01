// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Nancy incident taxonomy: loading and validating the YAML axis files.
//!
//! The taxonomy under `taxonomy/v0/` is the project's source of truth. Everything built later
//! (questionnaire, ledger events, tracker tags, gap reports) is generated from, or checked
//! against, it. This module is deliberately strict: a typo in a key, an empty Spanish
//! definition or a duplicate id must fail loudly rather than silently produce a bad record.
//!
//! * [`model`]: the structs the YAML files deserialize into.
//! * [`loader`]: reads a taxonomy directory and collects every problem it finds.
//! * [`validate`]: the rules that serde cannot express (ids, languages, sources, deprecation).
//! * [`build`]: the compiler from the taxonomy to the incident schema, docs, Uwazi CSVs and the
//!   GlobaLeaks questionnaire.
//! * [`crosswalk`]: mappings from the taxonomy to external lists, and their offline check.

use std::fmt;

pub mod build;
pub mod crosswalk;
pub mod loader;
pub mod model;
pub mod validate;

/// Where the shipped taxonomy lives, relative to the repository root.
pub const DEFAULT_PATH: &str = "taxonomy/v0";

/// One problem found in the taxonomy.
///
/// `location` is `axis.term` for a term, `axis` for an axis, or a file name for problems that
/// belong to a file (YAML syntax, unknown keys, `VERSION`, `CHANGELOG.md`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub location: String,
    pub message: String,
}

impl Issue {
    pub fn new(location: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            location: location.into(),
            message: message.into(),
        }
    }
}

impl fmt::Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.location, self.message)
    }
}
