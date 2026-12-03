// SPDX-License-Identifier: AGPL-3.0-or-later
//! The claims-diff feed (Patch 16, ADR-0012): what changed in a tagged clause, confirmed by a person.
//!
//! ```text
//!   versions repository (git) + tags.json of both versions (Patch 15)
//!        │  nancy claims draft: passages that were added, removed or changed
//!        ▼
//!   nancy claims review-export ──► review.csv ──► a person classifies and writes EN and ES
//!                                                       │
//!   nancy claims approve ◄──────────────────────────────┘   one file per entry, never overwritten
//!        │            nancy claims correct: a correction or retraction, added beside the entry
//!        ▼
//!   nancy claims build ──► Atom feeds and a static site, in English and Spanish
//! ```
//!
//! What the design rules out, and why:
//!
//! * **Nothing is published without a person's decision.** Only [`review::assess`] makes entries,
//!   and only from rows marked `publish` with a class, two summaries and a person's role.
//! * **Nancy does not judge meaning.** It says a passage was added, removed or changed. Whether a
//!   change softened or strengthened a statement is the reviewer's call.
//! * **A summary says what changed, not why.** [`review::check_summary`] refuses a list of words
//!   that attribute intent or judge. It is a net with holes; the reviewer is the real check.
//! * **No network.** [`git`] reads a local clone with the local `git` program. Nancy fetches and
//!   uploads nothing (red lines 12 and 13).
//! * **No ledger case id is ever published.** A change may link to a *public* case only.
//!
//! Modules: [`git`] (the versions repository), [`diff`] (passages), [`draft`] (proposed changes),
//! [`review`] (the review file), [`entry`] (published entries and corrections), [`site`] (feeds and
//! pages), [`commands`] (the `nancy claims` commands).

use std::fmt;

use serde::{Deserialize, Serialize};

pub mod commands;
pub mod diff;
pub mod draft;
pub mod entry;
pub mod git;
pub mod review;
pub mod site;

/// What a reviewer says a change is (Patch 16, step 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeClass {
    Added,
    Removed,
    Softened,
    Strengthened,
    RewordedOnly,
}

impl ChangeClass {
    pub fn as_str(self) -> &'static str {
        match self {
            ChangeClass::Added => "added",
            ChangeClass::Removed => "removed",
            ChangeClass::Softened => "softened",
            ChangeClass::Strengthened => "strengthened",
            ChangeClass::RewordedOnly => "reworded_only",
        }
    }

    /// English words, and the Spanish ones a Chilean reviewer would type.
    pub fn parse(text: &str) -> Option<ChangeClass> {
        match text.to_lowercase().as_str() {
            "added" | "añadido" | "agregado" => Some(ChangeClass::Added),
            "removed" | "eliminado" => Some(ChangeClass::Removed),
            "softened" | "debilitado" | "atenuado" => Some(ChangeClass::Softened),
            "strengthened" | "reforzado" => Some(ChangeClass::Strengthened),
            "reworded_only" | "solo_redaccion" | "solo_redacción" => {
                Some(ChangeClass::RewordedOnly)
            }
            _ => None,
        }
    }

    /// Can a change with these sides be given this class? A passage with no earlier text was not
    /// "removed", and a reworded passage needs both texts.
    pub fn fits(self, has_before: bool, has_after: bool) -> bool {
        match self {
            ChangeClass::Added => !has_before && has_after,
            ChangeClass::Removed => has_before && !has_after,
            ChangeClass::Softened | ChangeClass::Strengthened => has_before || has_after,
            ChangeClass::RewordedOnly => has_before && has_after,
        }
    }
}

impl fmt::Display for ChangeClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The same thing said in both languages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bi {
    pub en: String,
    pub es: String,
}

/// `YYYY-MM-DD`, with a month and day in range.
pub fn is_date(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(at, b)| at == 4 || at == 7 || b.is_ascii_digit())
    {
        return false;
    }
    let month: u32 = value[5..7].parse().unwrap_or(0);
    let day: u32 = value[8..10].parse().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

/// A web address safe to put in a link: `https`, no spaces, quotes, angle brackets or controls.
pub fn is_https_url(text: &str) -> bool {
    text.len() <= 2_000
        && text.strip_prefix("https://").is_some_and(|rest| {
            !rest.is_empty()
                && !rest.starts_with('/')
                && rest
                    .chars()
                    .all(|c| !c.is_whitespace() && !c.is_control() && !"\"'<>\\`".contains(c))
        })
}

/// A full git object id: 40 (SHA-1) or 64 (SHA-256) lowercase hex characters.
pub fn is_commit_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64)
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The id of one change: a hash of what it is about. The same change always has the same id, so it
/// cannot be published twice, and an edit to any of these in a published file is noticed.
pub fn change_id(
    doc: &str,
    from_commit: &str,
    to_commit: &str,
    tag: &str,
    before: Option<&str>,
    after: Option<&str>,
) -> String {
    let mut buffer = Vec::new();
    for part in [
        "nancy-claims-change-v1",
        doc,
        from_commit,
        to_commit,
        tag,
        before.unwrap_or(""),
        after.unwrap_or(""),
    ] {
        buffer.extend_from_slice(&(part.len() as u64).to_be_bytes());
        buffer.extend_from_slice(part.as_bytes());
    }
    crate::tagging::text::sha256_hex(&buffer)[..16].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_must_fit_the_sides_a_change_has() {
        assert!(ChangeClass::Added.fits(false, true));
        assert!(!ChangeClass::Added.fits(true, true));
        assert!(!ChangeClass::Removed.fits(true, true));
        assert!(ChangeClass::Softened.fits(false, true));
        assert!(!ChangeClass::RewordedOnly.fits(true, false));
    }

    #[test]
    fn only_plain_https_addresses_become_links() {
        assert!(is_https_url("https://example.org/a%20b"));
        for bad in [
            "http://example.org",
            "javascript:alert(1)",
            "https://",
            "https://a b",
            "https://x.org/\"><script>",
        ] {
            assert!(!is_https_url(bad), "{bad}");
        }
    }

    #[test]
    fn the_change_id_depends_on_every_part_and_their_boundaries() {
        let id = |b, a| change_id("d", "f", "t", "g", b, a);
        assert_eq!(id(Some("x"), None), id(Some("x"), None));
        assert_ne!(id(Some("x"), None), id(None, Some("x")));
        assert_ne!(id(Some("ab"), Some("c")), id(Some("a"), Some("bc")));
    }
}
