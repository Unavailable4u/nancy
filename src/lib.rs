// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nancy: report-to-remedy accountability tooling for mental and biometric privacy cases.
//!
//! Each patch adds a module here (taxonomy, cases, ledger, shred, lifecycle, promotion, ...) and, where needed,
//! a sub-command group in [`cli`].

pub mod aggregate;
pub mod cases;
pub mod claims;
pub mod cli;
pub mod export;
pub mod ledger;
pub mod lifecycle;
pub mod promotion;
pub mod receipt;
pub mod regime;
pub mod shred;
pub mod tagging;
pub mod taxonomy;

/// The Nancy version, taken from `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
