// SPDX-License-Identifier: AGPL-3.0-or-later
//! Public case records: loading, validating and summarising `cases/public/*.yaml`.
//!
//! The seed set is built from public records and reputable reporting only. This module exists so
//! that every coded value can be traced to the taxonomy and to a cited source, and so that the
//! rules in `cases/public/README.md` fail loudly in CI instead of relying on memory.
//!
//! * [`model`]: the structs the YAML files deserialize into.
//! * [`loader`]: reads a case directory and collects every problem it finds.
//! * [`validate`]: the rules serde cannot express, checked against the taxonomy.
//! * [`summary`]: counts by axis value.

pub mod loader;
pub mod model;
pub mod summary;
pub mod validate;

/// Where the shipped seed set lives, relative to the repository root.
pub const DEFAULT_PATH: &str = "cases/public";
