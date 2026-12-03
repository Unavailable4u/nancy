// SPDX-License-Identifier: AGPL-3.0-or-later
//! A draft: the changes between two recorded versions, before any person has looked at them.
//!
//! The tags of each version come from `tags.json` files written by `nancy tagging publish`
//! (Patch 15). That command leaves stale tags out, so keep the file published while each version
//! was current and give both here. A version must be listed there as fully reviewed, or the person
//! must say that it has no tagged clause: otherwise a missing tag would read as a removed clause.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::tagging::definitions::Definitions;
use crate::tagging::review::{PUBLISHED_FORMAT, PUBLISHED_FORMAT_VERSION};
use crate::tagging::text::{DocId, Document};

use super::diff::{diff, Span};
use super::git::{Version, VersionsRepo};
use super::{change_id, is_commit_id};

pub const FORMAT: &str = "nancy-claims-draft";
pub const FORMAT_VERSION: u32 = 1;
const MAX_FILE_BYTES: usize = 16 * 1024 * 1024;

/// Where the knowledge of a version's tags came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TagCoverage {
    /// Listed as fully reviewed in a published tags file.
    Reviewed,
    /// A person said this version has no tagged clause.
    DeclaredNone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VersionRef {
    pub commit: String,
    pub date: String,
    pub sha256: String,
    pub tags: TagCoverage,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftChange {
    pub id: String,
    pub tag: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

impl DraftChange {
    /// What Nancy can say without judging: `added`, `removed` or `changed`.
    pub fn found(&self) -> &'static str {
        match (&self.before, &self.after) {
            (None, _) => "added",
            (_, None) => "removed",
            _ => "changed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub format: String,
    pub format_version: u32,
    pub draft_id: String,
    pub doc_id: String,
    pub from: VersionRef,
    pub to: VersionRef,
    /// Recorded versions between `from` and `to` that this draft does not look at.
    pub versions_between: usize,
    pub changes: Vec<DraftChange>,
    /// For the reviewer only; never published.
    pub untagged_removed: Vec<String>,
    pub untagged_added: Vec<String>,
    pub notes: Vec<String>,
}

#[derive(Deserialize)]
struct TagsFile {
    format: String,
    format_version: u32,
    documents: Vec<TagsDocument>,
    tags: Vec<TagsTag>,
}

#[derive(Deserialize)]
struct TagsDocument {
    doc_id: String,
    text_sha256: String,
    fully_reviewed: bool,
}

#[derive(Deserialize)]
struct TagsTag {
    doc_id: String,
    text_sha256: String,
    tag: String,
    start: usize,
    end: usize,
    quote: String,
    reviewers: Vec<String>,
}

/// The reviewed tags of one version, from every file that lists it as fully reviewed.
fn tags_of(
    files: &[PathBuf],
    defs: &Definitions,
    doc: &DocId,
    document: &Document,
) -> Result<Option<Vec<Span>>, String> {
    let mut found: Option<BTreeSet<(String, usize, usize)>> = None;
    for path in files {
        let name = path.display();
        let raw = crate::receipt::read_limited(path, MAX_FILE_BYTES)
            .map_err(|err| format!("cannot read {name}: {err}"))?;
        let file: TagsFile = serde_json::from_slice(&raw)
            .map_err(|err| format!("{name}: not a published tags file ({err})"))?;
        if file.format != PUBLISHED_FORMAT || file.format_version != PUBLISHED_FORMAT_VERSION {
            return Err(format!("{name}: not a {PUBLISHED_FORMAT} file"));
        }
        let same = |d: &str, sha: &str| d == doc.as_str() && sha == document.sha256();
        if !file
            .documents
            .iter()
            .any(|d| same(&d.doc_id, &d.text_sha256) && d.fully_reviewed)
        {
            continue;
        }
        let mut spans = BTreeSet::new();
        for tag in file.tags.iter().filter(|t| same(&t.doc_id, &t.text_sha256)) {
            if !defs.has(&tag.tag) || tag.reviewers.is_empty() {
                return Err(format!("{name}: a tag is unknown or has no reviewer"));
            }
            if document.slice(tag.start, tag.end) != Some(tag.quote.as_str()) {
                return Err(format!(
                    "{name}: a tag's quote is not at its offsets in {doc}"
                ));
            }
            spans.insert((tag.tag.clone(), tag.start, tag.end));
        }
        if found.as_ref().is_some_and(|before| *before != spans) {
            return Err(format!(
                "two tags files disagree about a version of {doc}; give only the one that is right"
            ));
        }
        found = Some(spans);
    }
    Ok(found.map(|set| {
        set.into_iter()
            .map(|(tag, start, end)| Span { tag, start, end })
            .collect()
    }))
}

pub struct DraftInput<'a> {
    pub doc: &'a DocId,
    /// Default: the version recorded before `to`.
    pub from: Option<&'a str>,
    pub to: &'a str,
    pub tags: &'a [PathBuf],
    pub no_tags_before: bool,
    pub no_tags_after: bool,
}

fn side(
    input: &DraftInput<'_>,
    defs: &Definitions,
    version: &Version,
    declared_none: bool,
    which: &str,
) -> Result<(Vec<Span>, VersionRef), String> {
    let found = tags_of(input.tags, defs, input.doc, &version.document)?;
    let (spans, coverage) = match (found, declared_none) {
        (Some(spans), false) => (spans, TagCoverage::Reviewed),
        (None, true) => (Vec::new(), TagCoverage::DeclaredNone),
        (Some(_), true) => {
            return Err(format!(
                "--no-tags {which} was given, but a tags file lists that version"
            ))
        }
        (None, false) => {
            return Err(format!(
                "the {which} version (commit {}, text {}) is not listed as fully reviewed in any tags file. Review it (nancy tagging), or, if you have read it and it has no tagged clause, pass --no-tags {which}",
                version.commit,
                version.document.sha256()
            ))
        }
    };
    let reference = VersionRef {
        commit: version.commit.clone(),
        date: version.date.clone(),
        sha256: version.document.sha256().to_string(),
        tags: coverage,
    };
    Ok((spans, reference))
}

pub fn build(
    repo: &VersionsRepo,
    defs: &Definitions,
    input: &DraftInput<'_>,
) -> Result<Draft, String> {
    let history = repo.history(input.doc, input.to)?;
    let to_commit = &history[0];
    let from_commit = match input.from {
        Some(rev) => repo.history(input.doc, rev)?.remove(0),
        None => history
            .get(1)
            .cloned()
            .ok_or("there is only one recorded version: nothing to compare")?,
    };
    let position = history
        .iter()
        .position(|c| *c == from_commit)
        .ok_or("--from must be an earlier version than --to")?;
    if position == 0 {
        return Err("--from and --to are the same version".to_string());
    }
    let old = repo.version(input.doc, &from_commit)?;
    let new = repo.version(input.doc, to_commit)?;
    let (old_spans, from) = side(input, defs, &old, input.no_tags_before, "before")?;
    let (new_spans, to) = side(input, defs, &new, input.no_tags_after, "after")?;
    let found = diff(
        old.document.text(),
        &old_spans,
        new.document.text(),
        &new_spans,
    );
    let changes: Vec<DraftChange> = found
        .changes
        .into_iter()
        .map(|c| DraftChange {
            id: change_id(
                input.doc.as_str(),
                &from.commit,
                &to.commit,
                &c.tag,
                c.before.as_deref(),
                c.after.as_deref(),
            ),
            tag: c.tag,
            before: c.before,
            after: c.after,
        })
        .collect();
    // The same passage twice in one text gives the same change twice: keep one.
    let mut seen = BTreeSet::new();
    let changes: Vec<DraftChange> = changes
        .into_iter()
        .filter(|c| seen.insert(c.id.clone()))
        .collect();
    let mut key = format!("{}\0{}\0{}", input.doc, from.commit, to.commit);
    for change in &changes {
        key.push('\0');
        key.push_str(&change.id);
    }
    Ok(Draft {
        format: FORMAT.to_string(),
        format_version: FORMAT_VERSION,
        draft_id: crate::tagging::text::sha256_hex(key.as_bytes())[..16].to_string(),
        doc_id: input.doc.to_string(),
        from,
        to,
        versions_between: position - 1,
        changes,
        untagged_removed: found.untagged_removed,
        untagged_added: found.untagged_added,
        notes: found.notes,
    })
}

/// Read every draft in a folder, keyed by change id.
pub fn load_dir(dir: &Path) -> Result<BTreeMap<String, (Draft, usize)>, String> {
    let entries =
        std::fs::read_dir(dir).map_err(|err| format!("cannot read {}: {err}", dir.display()))?;
    let mut paths: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "json") && p.is_file())
        .collect();
    paths.sort();
    let mut out = BTreeMap::new();
    for path in paths {
        let name = path.display();
        let raw = crate::receipt::read_limited(&path, MAX_FILE_BYTES)
            .map_err(|err| format!("cannot read {name}: {err}"))?;
        let draft: Draft =
            serde_json::from_slice(&raw).map_err(|err| format!("{name}: not a draft ({err})"))?;
        if draft.format != FORMAT
            || draft.format_version != FORMAT_VERSION
            || DocId::new(&draft.doc_id).is_err()
            || !is_commit_id(&draft.from.commit)
            || !is_commit_id(&draft.to.commit)
        {
            return Err(format!("{name}: not a {FORMAT} file"));
        }
        for (at, change) in draft.changes.iter().enumerate() {
            let expected = change_id(
                &draft.doc_id,
                &draft.from.commit,
                &draft.to.commit,
                &change.tag,
                change.before.as_deref(),
                change.after.as_deref(),
            );
            if change.id != expected {
                return Err(format!("{name}: a change was edited after it was drafted"));
            }
            out.insert(change.id.clone(), (draft.clone(), at));
        }
    }
    Ok(out)
}
