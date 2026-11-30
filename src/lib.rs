// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nancy: report-to-remedy accountability tooling for mental and biometric privacy cases.
//!
//! Each patch adds a module here (taxonomy, ledger, shred, deletion, ...) and, where needed,
//! a sub-command group in [`cli`].

pub mod cli;
pub mod taxonomy;

/// The Nancy version, taken from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
