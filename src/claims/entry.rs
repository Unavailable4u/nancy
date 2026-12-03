// SPDX-License-Identifier: AGPL-3.0-or-later
//! Published entries and their corrections (Patch 16, steps 3 and 5).
//!
//! An entry is one file, `<id>.json`, written once. A mistake is not edited away: a correction or a
//! retraction is a second file, `<id>.c1.json`, `<id>.c2.json`, and the feed shows both. The folder
//! is the record; keep it in version control.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::ledger::ActorRole;
use crate::tagging::text::DocId;

use super::draft::VersionRef;
use super::review::check_summaries;
use super::{change_id, is_commit_id, is_date, is_https_url, Bi, ChangeClass};

pub const ENTRY_FORMAT: &str = "nancy-claims-entry";
pub const CORRECTION_FORMAT: &str = "nancy-claims-correction";
pub const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: usize = 8 * 1024 * 1024;

/// A public case with a documented connection to the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RelatedCase {
    pub slug: String,
    pub title: String,
    /// Where the connection is documented.
    pub source_url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Linked {
    pub version: VersionRef,
    /// The exact version in the public versions repository.
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub format: String,
    pub format_version: u32,
    pub id: String,
    pub doc_id: String,
    pub tag: String,
    pub tag_label: Bi,
    pub class: ChangeClass,
    pub from: Linked,
    pub to: Linked,
    pub versions_between: usize,
    pub before: Option<String>,
    pub after: Option<String>,
    pub summary: Bi,
    pub related_case: Option<RelatedCase>,
    pub reviewer_role: String,
    /// The day a person approved it, `YYYY-MM-DD`.
    pub published_on: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CorrectionKind {
    Correction,
    Retraction,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Correction {
    pub format: String,
    pub format_version: u32,
    pub entry_id: String,
    pub number: u32,
    pub kind: CorrectionKind,
    /// What was wrong, said publicly.
    pub note: Bi,
    /// The summary that replaces the earlier one.
    pub summary: Option<Bi>,
    /// The class that replaces the earlier one.
    pub class: Option<ChangeClass>,
    pub reviewer_role: String,
    pub date: String,
}

/// An entry with its corrections, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub entry: Entry,
    pub corrections: Vec<Correction>,
}

impl Published {
    pub fn retracted(&self) -> bool {
        self.corrections
            .iter()
            .any(|c| c.kind == CorrectionKind::Retraction)
    }

    pub fn summary(&self) -> &Bi {
        self.corrections
            .iter()
            .rev()
            .find_map(|c| c.summary.as_ref())
            .unwrap_or(&self.entry.summary)
    }

    pub fn class(&self) -> ChangeClass {
        self.corrections
            .iter()
            .rev()
            .find_map(|c| c.class)
            .unwrap_or(self.entry.class)
    }

    pub fn updated(&self) -> &str {
        self.corrections
            .last()
            .map_or(&self.entry.published_on, |c| &c.date)
    }
}

pub fn is_person_role(text: &str) -> bool {
    matches!(text.parse::<ActorRole>(), Ok(role) if role != ActorRole::System)
}

fn check_entry(e: &Entry) -> Result<(), String> {
    if e.format != ENTRY_FORMAT || e.format_version != FORMAT_VERSION {
        return Err(format!("not a {ENTRY_FORMAT} file"));
    }
    DocId::new(&e.doc_id).map_err(|err| err.to_string())?;
    for side in [&e.from, &e.to] {
        if !is_commit_id(&side.version.commit)
            || !is_date(&side.version.date)
            || !is_https_url(&side.url)
            || !side.url.contains(&side.version.commit)
        {
            return Err("a version is not cited exactly".to_string());
        }
    }
    let id = change_id(
        &e.doc_id,
        &e.from.version.commit,
        &e.to.version.commit,
        &e.tag,
        e.before.as_deref(),
        e.after.as_deref(),
    );
    if id != e.id {
        return Err("the cited versions or passages were edited after approval".to_string());
    }
    if !e.class.fits(e.before.is_some(), e.after.is_some()) {
        return Err("the class does not fit the passages".to_string());
    }
    if !is_person_role(&e.reviewer_role) || !is_date(&e.published_on) {
        return Err("no review by a person is recorded".to_string());
    }
    if e.related_case
        .as_ref()
        .is_some_and(|c| !is_https_url(&c.source_url))
    {
        return Err("a related case needs an https source".to_string());
    }
    check_summaries(&e.summary)
}

pub fn check_correction(c: &Correction, entry: &Published) -> Result<(), String> {
    if c.format != CORRECTION_FORMAT || c.format_version != FORMAT_VERSION {
        return Err(format!("not a {CORRECTION_FORMAT} file"));
    }
    if c.entry_id != entry.entry.id || c.number as usize != entry.corrections.len() + 1 {
        return Err("corrections must be numbered 1, 2, 3 with none missing".to_string());
    }
    if entry.retracted() {
        return Err("the entry is retracted; nothing follows a retraction".to_string());
    }
    if !is_person_role(&c.reviewer_role) || !is_date(&c.date) {
        return Err("no review by a person is recorded".to_string());
    }
    if c.date.as_str() < entry.updated() {
        return Err("the date is earlier than what it corrects".to_string());
    }
    if c.note.en.trim().is_empty() || c.note.es.trim().is_empty() {
        return Err("a correction needs a note in English and in Spanish".to_string());
    }
    match c.kind {
        CorrectionKind::Retraction if c.summary.is_some() || c.class.is_some() => {
            return Err("a retraction replaces nothing".to_string())
        }
        CorrectionKind::Correction => {
            if let Some(summary) = &c.summary {
                check_summaries(summary)?;
            }
            if c.class
                .is_some_and(|k| !k.fits(entry.entry.before.is_some(), entry.entry.after.is_some()))
            {
                return Err("the class does not fit the passages".to_string());
            }
        }
        CorrectionKind::Retraction => {}
    }
    Ok(())
}

fn read<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T, String> {
    let raw = crate::receipt::read_limited(path, MAX_FILE_BYTES).map_err(|err| err.to_string())?;
    serde_json::from_slice(&raw).map_err(|err| err.to_string())
}

pub fn to_json<T: Serialize>(value: &T) -> String {
    let mut json = serde_json::to_string_pretty(value).unwrap_or_default();
    json.push('\n');
    json
}

/// Read and check every entry and correction. A folder that does not exist holds no entries only
/// when `allow_missing`.
pub fn load_dir(
    dir: &Path,
    allow_missing: bool,
) -> Result<BTreeMap<String, Published>, Vec<String>> {
    let listing = match std::fs::read_dir(dir) {
        Ok(listing) => listing,
        Err(err) if allow_missing && err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(BTreeMap::new())
        }
        Err(err) => return Err(vec![format!("cannot read {}: {err}", dir.display())]),
    };
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    let mut corrections: Vec<(String, u32, PathBuf)> = Vec::new();
    let mut issues = Vec::new();
    for path in listing.filter_map(Result::ok).map(|e| e.path()) {
        if path.extension().is_none_or(|x| x != "json") {
            continue;
        }
        let stem = path
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        match stem.split_once(".c") {
            Some((id, number)) => match number.parse() {
                Ok(number) => corrections.push((id.to_string(), number, path)),
                Err(_) => issues.push(format!("{stem}.json: unexpected file name")),
            },
            None => entries.push((stem, path)),
        }
    }
    let mut out = BTreeMap::new();
    for (stem, path) in entries {
        match read::<Entry>(&path).and_then(|e| check_entry(&e).map(|()| e)) {
            Ok(entry) if entry.id == stem => {
                out.insert(
                    stem,
                    Published {
                        entry,
                        corrections: Vec::new(),
                    },
                );
            }
            Ok(_) => issues.push(format!("{stem}.json: the file name is not the entry id")),
            Err(why) => issues.push(format!("{stem}.json: {why}")),
        }
    }
    corrections.sort();
    for (id, number, path) in corrections {
        let name = format!("{id}.c{number}.json");
        let Some(published) = out.get_mut(&id) else {
            issues.push(format!("{name}: there is no entry {id}"));
            continue;
        };
        match read::<Correction>(&path) {
            Ok(c) if c.number == number => match check_correction(&c, published) {
                Ok(()) => published.corrections.push(c),
                Err(why) => issues.push(format!("{name}: {why}")),
            },
            Ok(_) => issues.push(format!("{name}: the number inside differs")),
            Err(why) => issues.push(format!("{name}: {why}")),
        }
    }
    if issues.is_empty() {
        Ok(out)
    } else {
        issues.sort();
        Err(issues)
    }
}
