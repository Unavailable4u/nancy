// SPDX-License-Identifier: AGPL-3.0-or-later
//! Review and publication (Patch 15, steps 3 and 6): a person decides every proposed tag, and only
//! decided tags that still fit their text are published.
//!
//! A reviewer works in a CSV ([`export`] writes it; a spreadsheet edits it). Each row is one proposed
//! tag: `doc_id`, `text_sha256`, `run_id`, `tag`, `start`, `end` and `quote` say what was proposed and
//! are **not to be edited**; the reviewer fills `decision` (`accept`, `reject` or `correct`),
//! `corrected_tag` (for `correct`) and `reviewer_role`. A reviewer who finds a passage the model
//! missed adds a row with `run_id` `human`, blank `start` and `end`, the exact `quote`, `accept`.
//!
//! [`assess`] then checks every row against the proposals and the current text and publishes a tag
//! only when **all** of these hold:
//!
//! 1. the row matches a proposal of its run, byte for byte (or is a `human` row);
//! 2. it has a decision of `accept` or `correct` and a reviewer role (a person's role: never `system`);
//! 3. the text in the versions folder still hashes to the `text_sha256` that was reviewed;
//! 4. the quote is at the stated offsets in that text;
//! 5. no other row about the same passage was decided differently.
//!
//! Rule 3 is the re-review rule of step 6. A policy that changed has a new hash; every tag on the old
//! one is *stale* and is not published until the new text has been proposed on and reviewed. Nothing
//! needs to know what changed.
//!
//! **What a role is.** The reviewer column holds a role, not a name, like every actor in Nancy. It is
//! a label: nothing here shows that a person with that role did the review. That is the same limit
//! as the promotion gate's (red line 4), and it is stated in the published file.

use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::csvio;
use super::definitions::Definitions;
use super::proposal::{echo, Hosting, ProposalFile};
use super::text::{is_sha256_hex, DocId, Versions};
use super::Language;
use crate::ledger::ActorRole;

/// The columns of the review file, in order.
pub const HEADER: [&str; 10] = [
    "doc_id",
    "text_sha256",
    "run_id",
    "tag",
    "start",
    "end",
    "quote",
    "decision",
    "corrected_tag",
    "reviewer_role",
];

/// The `run_id` of a tag a person added.
pub const HUMAN: &str = "human";

pub const PUBLISHED_FORMAT: &str = "nancy-clause-tags";
pub const PUBLISHED_FORMAT_VERSION: u32 = 1;

/// What the published file says about its own limits, in the file, where it travels with the data.
pub const LIMITS: &str = "Every tag here was accepted or corrected by a person with the recorded reviewer role. A role is a label: nothing in this file shows that a particular person did the review. A document with no tag may have had none proposed, or none accepted; a document appears only if at least one passage of it was proposed or added. A tag records what a policy says, not whether it is true or lawful.";

// ---------------------------------------------------------------------------------------------
// The review file
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Decision {
    Accept,
    Reject,
    Correct,
}

impl Decision {
    /// English words, and the Spanish ones a Chilean reviewer would type.
    fn parse(text: &str) -> Option<Decision> {
        match text.to_lowercase().as_str() {
            "accept" | "aceptar" => Some(Decision::Accept),
            "reject" | "rechazar" => Some(Decision::Reject),
            "correct" | "corregir" => Some(Decision::Correct),
            _ => None,
        }
    }
}

/// One row of the review file, read and checked for shape.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRow {
    /// The line it was on, for messages.
    pub line: usize,
    pub doc: DocId,
    pub text_sha256: String,
    pub run_id: String,
    pub tag: String,
    /// `None` only for a `human` row.
    pub span: Option<(usize, usize)>,
    pub quote: String,
    pub decision: Option<Decision>,
    pub corrected_tag: Option<String>,
    pub reviewer: Option<ActorRole>,
}

fn is_run_id(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The review file for a set of runs: one row per proposal, decisions blank.
pub fn export(files: &[ProposalFile]) -> String {
    let mut rows: Vec<(&ProposalFile, &super::proposal::Proposal)> = files
        .iter()
        .flat_map(|file| file.proposals.iter().map(move |p| (file, p)))
        .collect();
    rows.sort_by(|a, b| {
        (
            &a.0.doc_id,
            &a.0.text_sha256,
            a.1.start,
            a.1.end,
            &a.1.tag,
            &a.0.run_id,
        )
            .cmp(&(
                &b.0.doc_id,
                &b.0.text_sha256,
                b.1.start,
                b.1.end,
                &b.1.tag,
                &b.0.run_id,
            ))
    });
    let mut out = String::new();
    csvio::write_row(&mut out, &HEADER);
    for (file, p) in rows {
        let (start, end) = (p.start.to_string(), p.end.to_string());
        csvio::write_row(
            &mut out,
            &[
                &file.doc_id,
                &file.text_sha256,
                &file.run_id,
                &p.tag,
                &start,
                &end,
                &p.quote,
                "",
                "",
                "",
            ],
        );
    }
    out
}

/// Read a review file. Every problem is returned, with its line.
pub fn parse(text: &str, defs: &Definitions) -> Result<Vec<ReviewRow>, Vec<String>> {
    let rows = csvio::parse(text).map_err(|err| vec![err.to_string()])?;
    let Some((head, body)) = rows.split_first() else {
        return Err(vec!["the file is empty".to_string()]);
    };
    let header: Vec<&str> = head.cells.iter().map(|cell| cell.trim()).collect();
    if header != HEADER {
        return Err(vec![format!(
            "line {}: the first line must be the header: {}",
            head.line,
            HEADER.join(",")
        )]);
    }
    let mut parsed = Vec::new();
    let mut issues = Vec::new();
    for row in body {
        match parse_row(row, defs) {
            Ok(row) => parsed.push(row),
            Err(why) => issues.push(format!("line {}: {why}", row.line)),
        }
    }
    if issues.is_empty() {
        Ok(parsed)
    } else {
        Err(issues)
    }
}

fn parse_row(row: &csvio::Row, defs: &Definitions) -> Result<ReviewRow, String> {
    if row.cells.len() != HEADER.len() {
        return Err(format!(
            "expected {} cells, found {}",
            HEADER.len(),
            row.cells.len()
        ));
    }
    let cell = |index: usize| row.cells[index].trim();

    let doc = DocId::new(cell(0)).map_err(|err| err.to_string())?;
    let text_sha256 = cell(1);
    if !is_sha256_hex(text_sha256) {
        return Err("text_sha256 is not 64 lowercase hex characters".to_string());
    }
    let run_id = cell(2);
    let human = run_id == HUMAN;
    if !human && !is_run_id(run_id) {
        return Err(format!("run_id is not 16 hex characters or `{HUMAN}`"));
    }
    let tag = cell(3);
    if !defs.has(tag) {
        return Err(format!("{} is not a clause tag", echo(tag)));
    }

    let span = match (cell(4), cell(5)) {
        ("", "") => None,
        (start, end) => {
            let start: usize = start.parse().map_err(|_| "start is not a number")?;
            let end: usize = end.parse().map_err(|_| "end is not a number")?;
            if start >= end {
                return Err("start must be before end".to_string());
            }
            Some((start, end))
        }
    };
    match (human, span) {
        (true, Some(_)) => {
            return Err("a row added by a person has no offsets: leave start and end blank".into())
        }
        (false, None) => return Err("start and end are missing".to_string()),
        _ => {}
    }

    let quote = row.cells[6].clone();
    if quote.trim().is_empty() {
        return Err("quote is empty".to_string());
    }

    let decision =
        match cell(7) {
            "" => None,
            word => Some(Decision::parse(word).ok_or(
                "decision must be accept, reject or correct (or blank until it is decided)",
            )?),
        };
    let corrected_tag = match cell(8) {
        "" => None,
        other if defs.has(other) => Some(other.to_string()),
        other => return Err(format!("corrected_tag {} is not a clause tag", echo(other))),
    };
    let reviewer = match cell(9) {
        "" => None,
        word => match word.parse::<ActorRole>() {
            Ok(ActorRole::System) | Err(_) => return Err(
                "reviewer_role must be a person's role: recipient, custodian, lawyer or maintainer"
                    .to_string(),
            ),
            Ok(role) => Some(role),
        },
    };

    match decision {
        None if corrected_tag.is_some() => {
            return Err("corrected_tag is filled in but there is no decision".to_string())
        }
        Some(Decision::Accept | Decision::Reject) if corrected_tag.is_some() => {
            return Err("corrected_tag is only for the decision `correct`".to_string())
        }
        Some(Decision::Correct) => match &corrected_tag {
            None => return Err("the decision `correct` needs a corrected_tag".to_string()),
            Some(corrected) if corrected == tag => {
                return Err("corrected_tag is the same as tag".to_string())
            }
            Some(_) => {}
        },
        _ => {}
    }
    if decision.is_some() && reviewer.is_none() {
        return Err("a decision needs a reviewer_role".to_string());
    }
    if human && decision != Some(Decision::Accept) {
        return Err("a row added by a person must be marked accept".to_string());
    }

    Ok(ReviewRow {
        line: row.line,
        doc,
        text_sha256: text_sha256.to_string(),
        run_id: run_id.to_string(),
        tag: tag.to_string(),
        span,
        quote,
        decision,
        corrected_tag,
        reviewer,
    })
}

// ---------------------------------------------------------------------------------------------
// Assessment and publication
// ---------------------------------------------------------------------------------------------

/// Where a published tag came from.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Source {
    /// A model proposed it, in this run.
    Model {
        run_id: String,
        model: String,
        model_version: String,
        hosting: Hosting,
        run_date: String,
        prompt_sha256: String,
        definitions_sha256: String,
    },
    /// A reviewer added it.
    Human,
}

/// A tag that passed every rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PublishedTag {
    pub doc_id: String,
    pub text_sha256: String,
    pub tag: String,
    pub start: usize,
    pub end: usize,
    pub quote: String,
    /// The model's tag, when the reviewer corrected it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub proposed_tag: Option<String>,
    /// Reviewer roles, sorted. Never empty.
    pub reviewers: Vec<String>,
    pub sources: Vec<Source>,
}

/// What the review file says about one version of one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DocStatus {
    pub doc_id: String,
    pub text_sha256: String,
    /// The language the proposals were made in, when a proposals file says.
    pub language: Option<Language>,
    /// Passages decided `accept` or `correct`.
    pub accepted: usize,
    pub rejected: usize,
    /// Passages with no decision yet.
    pub unreviewed: usize,
    /// The text in the versions folder no longer has this hash. Nothing of this version is published.
    pub stale: bool,
}

impl DocStatus {
    /// Every passage of this version has a decision.
    pub fn fully_reviewed(&self) -> bool {
        self.unreviewed == 0
    }
}

/// The result of checking a review file against the proposals and the texts.
#[derive(Debug, Clone, Default)]
pub struct Assessment {
    pub published: Vec<PublishedTag>,
    pub documents: Vec<DocStatus>,
    /// Things that stop `publish`: an edited row, a missing text, a conflict.
    pub problems: Vec<String>,
    /// Things worth saying that do not stop it.
    pub notes: Vec<String>,
}

impl Assessment {
    pub fn stale(&self) -> impl Iterator<Item = &DocStatus> {
        self.documents.iter().filter(|doc| doc.stale)
    }

    pub fn unreviewed(&self) -> usize {
        self.documents
            .iter()
            .filter(|doc| !doc.stale)
            .map(|doc| doc.unreviewed)
            .sum()
    }

    pub fn rejected(&self) -> usize {
        self.documents
            .iter()
            .filter(|doc| !doc.stale)
            .map(|doc| doc.rejected)
            .sum()
    }
}

/// A row resolved against its run: the passage, and where the proposal came from.
struct Item<'a> {
    row: &'a ReviewRow,
    source: Source,
}

type GroupKey = (String, String, String, String);

/// Check a review file against the proposals of every run and the current texts, and work out what
/// is published.
pub fn assess(
    rows: &[ReviewRow],
    files: &[ProposalFile],
    versions: &mut Versions<'_>,
    defs: &Definitions,
) -> Assessment {
    let mut out = Assessment::default();
    let runs: BTreeMap<&str, &ProposalFile> = files
        .iter()
        .map(|file| (file.run_id.as_str(), file))
        .collect();

    let mut languages: BTreeMap<&str, Language> = BTreeMap::new();
    for file in files {
        if let Some(&before) = languages.get(file.doc_id.as_str()) {
            if before != file.language {
                out.problems.push(format!(
                    "{}: proposals disagree about the language ({before} and {})",
                    file.doc_id, file.language
                ));
            }
        } else {
            languages.insert(file.doc_id.as_str(), file.language);
        }
    }

    // Rule 1: every row is a proposal of its run, unchanged, or a person's addition.
    let mut groups: BTreeMap<GroupKey, Vec<Item<'_>>> = BTreeMap::new();
    for row in rows {
        let source = if row.run_id == HUMAN {
            Source::Human
        } else {
            let Some(file) = runs.get(row.run_id.as_str()) else {
                out.problems.push(format!(
                    "line {}: run {} is not in the proposals folder",
                    row.line, row.run_id
                ));
                continue;
            };
            if file.doc_id != row.doc.as_str() || file.text_sha256 != row.text_sha256 {
                out.problems.push(format!(
                    "line {}: run {} was made on another document or another text than this row says",
                    row.line, row.run_id
                ));
                continue;
            }
            let fits = row.span.is_some_and(|(start, end)| {
                file.proposals.iter().any(|p| {
                    p.tag == row.tag && p.start == start && p.end == end && p.quote == row.quote
                })
            });
            if !fits {
                out.problems.push(format!(
                    "line {}: this row is not one of the proposals of run {}; the columns doc_id to quote are not to be edited",
                    row.line, row.run_id
                ));
                continue;
            }
            Source::Model {
                run_id: file.run_id.clone(),
                model: file.run.model.clone(),
                model_version: file.run.model_version.clone(),
                hosting: file.run.hosting,
                run_date: file.run.run_date.clone(),
                prompt_sha256: file.run.prompt_sha256.clone(),
                definitions_sha256: file.run.definitions_sha256.clone(),
            }
        };
        let key = (
            row.doc.to_string(),
            row.text_sha256.clone(),
            row.tag.clone(),
            row.quote.clone(),
        );
        groups.entry(key).or_default().push(Item { row, source });
    }

    // Rule 3: which versions are still current? Each text is read once.
    let mut current: BTreeMap<String, Option<String>> = BTreeMap::new();
    for (doc, _, _, _) in groups.keys() {
        if current.contains_key(doc) {
            continue;
        }
        let Ok(id) = DocId::new(doc) else { continue };
        match versions.get(&id) {
            Ok(document) => {
                current.insert(doc.clone(), Some(document.sha256().to_string()));
            }
            Err(why) => {
                out.problems.push(why.to_string());
                current.insert(doc.clone(), None);
            }
        }
    }

    let mut statuses: BTreeMap<(String, String), DocStatus> = BTreeMap::new();
    let mut tags: BTreeMap<(String, String, String, usize, usize), PublishedTag> = BTreeMap::new();

    for ((doc, sha, tag, quote), items) in &groups {
        let status = statuses
            .entry((doc.clone(), sha.clone()))
            .or_insert_with(|| DocStatus {
                doc_id: doc.clone(),
                text_sha256: sha.clone(),
                language: languages.get(doc.as_str()).copied(),
                accepted: 0,
                rejected: 0,
                unreviewed: 0,
                stale: current
                    .get(doc)
                    .and_then(Option::as_ref)
                    .is_some_and(|now| now != sha),
            });

        // Rule 5: every row about the same passage must be decided the same way.
        let outcomes: BTreeSet<(Option<Decision>, Option<&String>)> = items
            .iter()
            .map(|item| (item.row.decision, item.row.corrected_tag.as_ref()))
            .collect();
        if outcomes.len() > 1 {
            let lines: Vec<String> = items.iter().map(|i| i.row.line.to_string()).collect();
            out.problems.push(format!(
                "lines {}: the same passage ({}) is decided differently, or only on some of these lines; decide them alike",
                lines.join(", "),
                echo(tag)
            ));
            continue;
        }
        let (decision, corrected) = outcomes.into_iter().next().unwrap_or((None, None));
        match decision {
            None => {
                status.unreviewed += 1;
                continue;
            }
            Some(Decision::Reject) => {
                status.rejected += 1;
                continue;
            }
            Some(Decision::Accept | Decision::Correct) => status.accepted += 1,
        }
        if status.stale || current.get(doc).is_none_or(Option::is_none) {
            continue;
        }

        // Rule 4: the quote is where it says, in the text that was reviewed.
        let Ok(id) = DocId::new(doc) else { continue };
        let Ok(document) = versions.get(&id) else {
            continue;
        };
        let mut span: Option<(usize, usize)> = None;
        let mut bad = false;
        for item in items {
            let found = match item.row.span {
                Some(span) => Some(span),
                None => match document.locate(quote) {
                    Ok(span) => Some(span),
                    Err(why) => {
                        out.problems.push(format!("line {}: {why}", item.row.line));
                        bad = true;
                        None
                    }
                },
            };
            if let Some(found) = found {
                if span.is_some_and(|before| before != found) {
                    out.problems.push(format!(
                        "line {}: two rows give different offsets for the same quote",
                        item.row.line
                    ));
                    bad = true;
                }
                span = Some(found);
            }
        }
        let Some((start, end)) = span.filter(|_| !bad) else {
            continue;
        };
        if document.slice(start, end) != Some(quote.as_str()) {
            out.problems.push(format!(
                "line {}: the quote is not at offsets {start} to {end} of the text with this hash",
                items[0].row.line
            ));
            continue;
        }

        let final_tag = corrected.cloned().unwrap_or_else(|| tag.clone());
        let published = tags
            .entry((doc.clone(), sha.clone(), final_tag.clone(), start, end))
            .or_insert_with(|| PublishedTag {
                doc_id: doc.clone(),
                text_sha256: sha.clone(),
                tag: final_tag,
                start,
                end,
                quote: quote.clone(),
                proposed_tag: corrected.map(|_| tag.clone()),
                reviewers: Vec::new(),
                sources: Vec::new(),
            });
        for item in items {
            if let Some(role) = item.row.reviewer {
                let role = role.as_str().to_string();
                if !published.reviewers.contains(&role) {
                    published.reviewers.push(role);
                }
            }
            if !published.sources.contains(&item.source) {
                published.sources.push(item.source.clone());
            }
        }
    }

    out.published = tags.into_values().collect();
    for tag in &mut out.published {
        tag.reviewers.sort();
        tag.sources.sort();
    }
    out.published.sort_by(|a, b| {
        (&a.doc_id, a.start, a.end, &a.tag).cmp(&(&b.doc_id, b.start, b.end, &b.tag))
    });
    out.documents = statuses.into_values().collect();

    let older = out
        .published
        .iter()
        .filter(|tag| {
            tag.sources.iter().any(|source| {
                matches!(source, Source::Model { definitions_sha256, .. } if *definitions_sha256 != defs.sha256)
            })
        })
        .count();
    if older > 0 {
        out.notes.push(format!(
            "{older} published tags were proposed under an earlier wording of the definitions than the one in the taxonomy folder now"
        ));
    }
    out
}

/// The published file: reviewed, current tags and where they came from.
pub fn published_json(
    assessment: &Assessment,
    defs: &Definitions,
    taxonomy_version: &str,
) -> String {
    #[derive(Serialize)]
    struct Document<'a> {
        doc_id: &'a str,
        text_sha256: &'a str,
        language: Option<Language>,
        fully_reviewed: bool,
        accepted: usize,
        rejected: usize,
        unreviewed: usize,
    }
    #[derive(Serialize)]
    struct File<'a> {
        format: &'a str,
        format_version: u32,
        taxonomy_version: &'a str,
        definitions_sha256: &'a str,
        definitions_status: &'a str,
        spanish_definitions_reviewed: bool,
        limits: &'a str,
        documents: Vec<Document<'a>>,
        tags: &'a [PublishedTag],
    }
    let file = File {
        format: PUBLISHED_FORMAT,
        format_version: PUBLISHED_FORMAT_VERSION,
        taxonomy_version,
        definitions_sha256: &defs.sha256,
        definitions_status: &defs.status,
        spanish_definitions_reviewed: defs.spanish_reviewed(),
        limits: LIMITS,
        documents: assessment
            .documents
            .iter()
            .filter(|doc| !doc.stale)
            .map(|doc| Document {
                doc_id: &doc.doc_id,
                text_sha256: &doc.text_sha256,
                language: doc.language,
                fully_reviewed: doc.fully_reviewed(),
                accepted: doc.accepted,
                rejected: doc.rejected,
                unreviewed: doc.unreviewed,
            })
            .collect(),
        tags: &assessment.published,
    };
    let mut json = serde_json::to_string_pretty(&file).unwrap_or_default();
    json.push('\n');
    json
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::tagging::proposal::{import, Hosting, ImportInput};
    use crate::tagging::text::Document;

    const PROMPT: &str = "1111111111111111111111111111111111111111111111111111111111111111";
    const TEXT: &str = "We never sell your data. You can ask us to delete your account. We may share data with partners.";

    fn defs() -> Definitions {
        Definitions::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/v0")).unwrap()
    }

    struct Setup {
        dir: tempfile::TempDir,
        file: ProposalFile,
        sha: String,
    }

    fn setup() -> Setup {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Example")).unwrap();
        std::fs::write(dir.path().join("Example/Policy.md"), TEXT).unwrap();
        let document = Document::from_bytes(TEXT.as_bytes().to_vec()).unwrap();
        let output = r#"{"tags":[
            {"tag":"sale_or_sharing","quote":"We never sell your data."},
            {"tag":"deletion_rights","quote":"You can ask us to delete your account."},
            {"tag":"sale_or_sharing","quote":"We may share data with partners."}
        ]}"#;
        let file = import(
            &ImportInput {
                doc_id: DocId::new("Example/Policy").unwrap(),
                language: Language::En,
                document: &document,
                model_output: output.as_bytes(),
                model: "test-model",
                model_version: "1",
                hosting: Hosting::Local,
                run_date: "2026-12-03",
                prompt_sha256: PROMPT,
            },
            &defs(),
        )
        .unwrap();
        Setup {
            dir,
            sha: document.sha256().to_string(),
            file,
        }
    }

    /// The export with `decisions` filled in, in row order (rows are sorted by offset).
    fn decided(setup: &Setup, decisions: &[(&str, &str, &str)]) -> String {
        let exported = export(std::slice::from_ref(&setup.file));
        let mut lines: Vec<String> = exported.lines().map(str::to_string).collect();
        assert_eq!(lines.len(), decisions.len() + 1);
        for (line, (decision, corrected, role)) in lines.iter_mut().skip(1).zip(decisions) {
            assert!(line.ends_with(",,,"), "{line}");
            line.truncate(line.len() - 3);
            line.push_str(&format!(",{decision},{corrected},{role}"));
        }
        lines.join("\n") + "\n"
    }

    fn run(setup: &Setup, csv: &str) -> Result<Assessment, Vec<String>> {
        let defs = defs();
        let rows = parse(csv, &defs)?;
        let mut versions = Versions::new(setup.dir.path());
        Ok(assess(
            &rows,
            std::slice::from_ref(&setup.file),
            &mut versions,
            &defs,
        ))
    }

    #[test]
    fn the_export_has_one_blank_row_per_proposal_in_text_order() {
        let s = setup();
        let csv = export(std::slice::from_ref(&s.file));
        let lines: Vec<&str> = csv.lines().collect();
        assert_eq!(lines[0], HEADER.join(","));
        assert_eq!(lines.len(), 4);
        assert!(lines[1].contains(",sale_or_sharing,0,24,"));
        assert!(lines[2].contains(",deletion_rights,25,63,"));
        assert!(lines[1..].iter().all(|line| line.ends_with(",,,")));
    }

    #[test]
    fn nothing_is_published_until_a_person_decides() {
        let s = setup();
        let out = run(&s, &export(std::slice::from_ref(&s.file))).unwrap();
        assert!(out.published.is_empty() && out.problems.is_empty());
        assert_eq!(out.unreviewed(), 3);
        assert!(!out.documents[0].fully_reviewed());
    }

    #[test]
    fn accepted_rejected_and_corrected_rows_are_handled_and_recorded() {
        let s = setup();
        let csv = decided(
            &s,
            &[
                ("accept", "", "maintainer"),
                ("reject", "", "lawyer"),
                ("correct", "corporate_transfer", "maintainer"),
            ],
        );
        let out = run(&s, &csv).unwrap();
        assert!(out.problems.is_empty(), "{:?}", out.problems);
        assert_eq!(out.published.len(), 2);
        let first = &out.published[0];
        assert_eq!(
            (first.tag.as_str(), first.start, first.end),
            ("sale_or_sharing", 0, 24)
        );
        assert_eq!(first.reviewers, ["maintainer"]);
        assert!(matches!(&first.sources[0], Source::Model { model, .. } if model == "test-model"));
        let corrected = &out.published[1];
        assert_eq!(corrected.tag, "corporate_transfer");
        assert_eq!(corrected.proposed_tag.as_deref(), Some("sale_or_sharing"));
        assert_eq!(out.rejected(), 1);
        assert!(out.documents[0].fully_reviewed());
        assert_eq!(out.documents[0].language, Some(Language::En));
    }

    #[test]
    fn spanish_decision_words_are_understood() {
        let s = setup();
        let csv = decided(
            &s,
            &[
                ("aceptar", "", "maintainer"),
                ("RECHAZAR", "", "lawyer"),
                ("Corregir", "model_training", "lawyer"),
            ],
        );
        let out = run(&s, &csv).unwrap();
        assert_eq!(out.published.len(), 2);
    }

    #[test]
    fn a_changed_policy_makes_every_tag_on_the_old_text_stale() {
        let s = setup();
        let csv = decided(
            &s,
            &[
                ("accept", "", "maintainer"),
                ("accept", "", "maintainer"),
                ("accept", "", "maintainer"),
            ],
        );
        assert_eq!(run(&s, &csv).unwrap().published.len(), 3);
        std::fs::write(
            s.dir.path().join("Example/Policy.md"),
            format!("{TEXT} We now also train models on your data."),
        )
        .unwrap();
        let out = run(&s, &csv).unwrap();
        assert!(out.published.is_empty(), "stale tags were published");
        assert!(out.problems.is_empty());
        let stale: Vec<_> = out.stale().collect();
        assert_eq!(stale.len(), 1);
        assert_eq!(stale[0].accepted, 3);
        assert_eq!(stale[0].text_sha256, s.sha);
        // Stale rows are not counted as awaiting review of this text.
        assert_eq!(out.unreviewed(), 0);
    }

    #[test]
    fn a_missing_text_is_a_problem_not_a_silent_skip() {
        let s = setup();
        std::fs::remove_file(s.dir.path().join("Example/Policy.md")).unwrap();
        let out = run(
            &s,
            &decided(
                &s,
                &[
                    ("accept", "", "maintainer"),
                    ("accept", "", "maintainer"),
                    ("accept", "", "maintainer"),
                ],
            ),
        )
        .unwrap();
        assert!(out.published.is_empty());
        assert_eq!(out.problems.len(), 1, "{:?}", out.problems);
        assert!(out.problems[0].contains("Example/Policy"));
    }

    #[test]
    fn an_edited_quote_or_offset_is_caught() {
        let s = setup();
        let csv = decided(
            &s,
            &[("accept", "", "maintainer"), ("", "", ""), ("", "", "")],
        );
        for (from, to) in [
            ("We never sell your data.", "We never sell your data!"),
            (",0,24,", ",0,23,"),
            (",deletion_rights,", ",model_training,"),
        ] {
            let edited = csv.replacen(from, to, 1);
            let out = run(&s, &edited).unwrap();
            assert!(
                out.problems.iter().any(|p| p.contains("not to be edited")),
                "`{from}` -> `{to}` was not caught: {:?}",
                out.problems
            );
        }
    }

    #[test]
    fn a_row_from_an_unknown_run_is_a_problem() {
        let s = setup();
        let csv = decided(
            &s,
            &[("accept", "", "maintainer"), ("", "", ""), ("", "", "")],
        )
        .replacen(&s.file.run_id, "0123456789abcdef", 1);
        let out = run(&s, &csv).unwrap();
        assert!(out.problems[0].contains("is not in the proposals folder"));
        assert!(out.published.is_empty());
    }

    #[test]
    fn a_decision_without_a_role_or_with_the_system_role_is_refused() {
        let s = setup();
        let no_role = decided(&s, &[("accept", "", ""), ("", "", ""), ("", "", "")]);
        assert!(run(&s, &no_role).unwrap_err()[0].contains("needs a reviewer_role"));
        let system = decided(&s, &[("accept", "", "system"), ("", "", ""), ("", "", "")]);
        assert!(run(&s, &system).unwrap_err()[0].contains("a person's role"));
        let word = decided(&s, &[("accept", "", "Maria"), ("", "", ""), ("", "", "")]);
        assert!(
            run(&s, &word).is_err(),
            "a name must not be accepted as a role"
        );
    }

    #[test]
    fn the_correct_decision_needs_a_different_valid_tag() {
        let s = setup();
        for (decision, corrected, want) in [
            ("correct", "", "needs a corrected_tag"),
            ("correct", "sale_or_sharing", "same as tag"),
            ("correct", "nonsense", "not a clause tag"),
            (
                "accept",
                "model_training",
                "only for the decision `correct`",
            ),
            ("maybe", "", "decision must be"),
        ] {
            let csv = decided(
                &s,
                &[
                    (decision, corrected, "maintainer"),
                    ("", "", ""),
                    ("", "", ""),
                ],
            );
            let issues = run(&s, &csv).unwrap_err();
            assert!(
                issues[0].contains(want),
                "{decision}/{corrected}: {issues:?}"
            );
        }
    }

    #[test]
    fn a_tag_a_person_added_is_located_and_published() {
        let s = setup();
        let mut csv = decided(&s, &[("", "", ""), ("", "", ""), ("", "", "")]);
        csv.push_str(&format!(
            "Example/Policy,{},human,model_training,,,You can ask us to delete your account.,accept,,lawyer\n",
            s.sha
        ));
        let out = run(&s, &csv).unwrap();
        assert!(out.problems.is_empty(), "{:?}", out.problems);
        assert_eq!(out.published.len(), 1);
        assert_eq!(out.published[0].sources, [Source::Human]);
        assert_eq!((out.published[0].start, out.published[0].end), (25, 63));
        assert_eq!(out.published[0].reviewers, ["lawyer"]);
    }

    #[test]
    fn rows_a_person_added_must_be_accepted_and_have_no_offsets() {
        let s = setup();
        let base = decided(&s, &[("", "", ""), ("", "", ""), ("", "", "")]);
        let row = |tail: &str| {
            format!(
                "{base}Example/Policy,{},human,model_training,{tail}\n",
                s.sha
            )
        };
        assert!(run(
            &s,
            &row(",,You can ask us to delete your account.,reject,,lawyer")
        )
        .is_err());
        assert!(run(
            &s,
            &row("1,5,You can ask us to delete your account.,accept,,lawyer")
        )
        .is_err());
        assert!(run(&s, &row(",,You can ask us to delete your account.,,,")).is_err());
    }

    #[test]
    fn a_quote_a_person_added_that_is_not_in_the_text_is_a_problem() {
        let s = setup();
        let mut csv = decided(&s, &[("", "", ""), ("", "", ""), ("", "", "")]);
        csv.push_str(&format!(
            "Example/Policy,{},human,model_training,,,We train models on everything.,accept,,lawyer\n",
            s.sha
        ));
        let out = run(&s, &csv).unwrap();
        assert!(out.published.is_empty());
        assert!(
            out.problems[0].contains("not in the text"),
            "{:?}",
            out.problems
        );
    }

    #[test]
    fn two_rows_for_one_passage_must_be_decided_alike() {
        let s = setup();
        let mut csv = decided(
            &s,
            &[("accept", "", "maintainer"), ("", "", ""), ("", "", "")],
        );
        csv.push_str(&format!(
            "Example/Policy,{},human,sale_or_sharing,,,We never sell your data.,accept,,lawyer\n",
            s.sha
        ));
        // Same passage, same tag, both accepted: one published tag, two reviewers.
        let out = run(&s, &csv).unwrap();
        assert!(out.problems.is_empty(), "{:?}", out.problems);
        assert_eq!(out.published.len(), 1);
        assert_eq!(out.published[0].reviewers, ["lawyer", "maintainer"]);
        assert_eq!(out.published[0].sources.len(), 2);
        // Decided on one row and left blank on its twin: refused.
        let mut csv2 = decided(
            &s,
            &[("accept", "", "maintainer"), ("", "", ""), ("", "", "")],
        );
        csv2.push_str(&format!(
            "Example/Policy,{},{},sale_or_sharing,0,24,We never sell your data.,,,\n",
            s.sha, s.file.run_id
        ));
        let out2 = run(&s, &csv2).unwrap();
        assert!(
            out2.problems
                .iter()
                .any(|p| p.contains("decided differently")),
            "{:?}",
            out2.problems
        );
        assert!(out2.published.is_empty());
    }

    #[test]
    fn malformed_files_are_refused_with_every_problem() {
        let defs = defs();
        assert!(parse("", &defs).is_err());
        assert!(parse("a,b\n1,2\n", &defs).unwrap_err()[0].contains("must be the header"));
        let header = HEADER.join(",");
        let bad = format!("{header}\nonly,three,cells\n../x,zz,human,t,,,q,,,\n");
        let issues = parse(&bad, &defs).unwrap_err();
        assert_eq!(issues.len(), 2, "{issues:?}");
        assert!(issues[0].starts_with("line 2:") && issues[1].starts_with("line 3:"));
    }

    #[test]
    fn a_file_saved_by_spanish_locale_excel_is_read() {
        let s = setup();
        let csv = decided(
            &s,
            &[("accept", "", "maintainer"), ("", "", ""), ("", "", "")],
        );
        let semicolons = format!(
            "\u{feff}{}",
            csv.lines()
                .map(|line| {
                    let rows = csvio::parse(&format!("{line}\n")).unwrap();
                    rows[0]
                        .cells
                        .iter()
                        .map(|cell| format!("\"{}\"", cell.replace('"', "\"\"")))
                        .collect::<Vec<_>>()
                        .join(";")
                })
                .collect::<Vec<_>>()
                .join("\r\n")
        );
        let out = run(&s, &semicolons).unwrap();
        assert_eq!(out.published.len(), 1);
    }

    #[test]
    fn the_published_file_says_what_it_is_and_what_it_does_not_show() {
        let s = setup();
        let csv = decided(
            &s,
            &[
                ("accept", "", "maintainer"),
                ("reject", "", "maintainer"),
                ("reject", "", "maintainer"),
            ],
        );
        let out = run(&s, &csv).unwrap();
        let json = published_json(&out, &defs(), "0.1.0");
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["format"], PUBLISHED_FORMAT);
        assert_eq!(value["spanish_definitions_reviewed"], false);
        assert_eq!(value["tags"].as_array().unwrap().len(), 1);
        assert_eq!(value["tags"][0]["sources"][0]["kind"], "model");
        assert_eq!(value["tags"][0]["sources"][0]["model_version"], "1");
        assert_eq!(value["documents"][0]["fully_reviewed"], true);
        assert!(value["limits"]
            .as_str()
            .unwrap()
            .contains("A role is a label"));
        assert!(value["tags"][0].get("proposed_tag").is_none());
    }
}
