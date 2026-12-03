// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clause tagging (Patch 15, ADR-0011): a model proposes, a person decides.
//!
//! The terms collection (Patch 09) keeps versions of companies' public privacy policies and terms.
//! This module turns a version into **tags**: which passages are about data licences, sale or
//! sharing, deletion rights, "anonymised" claims, model training, law-enforcement access, corporate
//! transfer, or brain data. Patch 16 will diff those tags between versions.
//!
//! ```text
//!   version text ──► nancy tagging prompt ──► (a model, run by a person) ──► model output
//!                                                                              │
//!   nancy tagging import ◄────────────────────────────────────────────────────┘
//!        │  proposals: tag + exact quote + offsets, with the model, prompt and definitions recorded
//!        ▼
//!   nancy tagging review-export ──► review.csv ──► a person decides each row ──┐
//!                                                                              ▼
//!   nancy tagging status / publish ◄──────────── review.csv ── tags.json (only reviewed, current tags)
//!        │
//!        └─ nancy tagging evaluate / agreement: precision and recall against a hand-labelled gold set
//! ```
//!
//! What the design rules out, and why:
//!
//! * **Nancy never calls a model.** There is no network code (red lines 12 and 13; `cargo deny` bans
//!   the HTTP crates). A person runs the model, a local one by preference, and hands Nancy a file.
//! * **A tag that nobody reviewed is never published.** [`review::assess`] publishes only rows a
//!   person marked `accept` or `correct`, with a reviewer role.
//! * **A review applies to one exact text.** It is tied to the SHA-256 of the bytes reviewed
//!   ([`text`]). When a policy changes, the hash changes and the old tags stop applying: they have
//!   to be proposed and reviewed again (Patch 15, step 6).
//! * **A quote has to be in the text.** The model gives the quote; Nancy finds it, once, and
//!   computes the offsets. A quote that is not there, or is there twice, is rejected and counted.
//!
//! Modules: [`definitions`] (the tag definitions), [`text`] (documents and offsets), [`csvio`] (the
//! review file), [`proposal`] (runs and proposals), [`review`] (review and publication), [`eval`]
//! (gold set, precision and recall, agreement), [`commands`] (the `nancy tagging` commands).

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

pub mod commands;
pub mod csvio;
pub mod definitions;
pub mod eval;
pub mod proposal;
pub mod review;
pub mod text;

/// The prompt template, relative to the repository root. Its SHA-256 is the recorded prompt version.
pub const DEFAULT_PROMPT_TEMPLATE: &str = "tagging/prompt-v1.md";

/// The language of a policy text, and of the tag definitions shown with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    En,
    Es,
}

impl Language {
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Es => "es",
        }
    }

    /// The English name of the language, for the prompt.
    pub fn name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Es => "Spanish",
        }
    }
}

impl fmt::Display for Language {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl FromStr for Language {
    type Err = String;

    fn from_str(text: &str) -> Result<Language, String> {
        match text {
            "en" => Ok(Language::En),
            "es" => Ok(Language::Es),
            _ => Err("a language is `en` or `es`".to_string()),
        }
    }
}
