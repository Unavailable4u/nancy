// SPDX-License-Identifier: AGPL-3.0-or-later
//! What `nancy claims ...` does, apart from reading the command line (Patch 16, ADR-0012).
//!
//! Drafts and entries are written once and never overwritten. The site is made again from the
//! entries each time, so it is the only thing that is replaced.

use std::fs::OpenOptions;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::cases::loader as case_loader;
use crate::tagging::definitions::Definitions;
use crate::tagging::proposal;
use crate::tagging::text::DocId;

use super::draft::{self, DraftInput};
use super::entry::{
    self, check_correction, to_json, Correction, CorrectionKind, Entry, Linked, RelatedCase,
};
use super::git::VersionsRepo;
use super::review::{self, Approved};
use super::site::{self, SiteConfig};
use super::{is_date, is_https_url, Bi, ChangeClass};

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {message}");
    ExitCode::from(1)
}

fn show_all(problems: &[String]) {
    for problem in problems {
        eprintln!("problem: {problem}");
    }
}

fn write_new(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)
            .map_err(|err| format!("cannot create {}: {err}", parent.display()))?;
    }
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(content.as_bytes()))
        .map_err(|err| {
            format!(
                "cannot write {} (nothing is overwritten): {err}",
                path.display()
            )
        })
}

fn definitions(taxonomy: &Path) -> Result<Definitions, ExitCode> {
    Definitions::load(taxonomy).map_err(|issues| {
        show_all(&issues);
        ExitCode::from(1)
    })
}

fn day(given: Option<&str>) -> Result<String, ExitCode> {
    let date = match given {
        Some(date) => date.to_string(),
        None => proposal::today().map_err(fail)?,
    };
    if is_date(&date) {
        Ok(date)
    } else {
        Err(fail("a date is YYYY-MM-DD"))
    }
}

// ---------------------------------------------------------------------------------------------
// nancy claims history, draft, review-export
// ---------------------------------------------------------------------------------------------

pub fn history(versions_repo: &Path, doc: &str) -> ExitCode {
    let run = || -> Result<(), String> {
        let doc = DocId::new(doc).map_err(|err| err.to_string())?;
        let repo = VersionsRepo::open(versions_repo)?;
        for commit in repo.history(&doc, "HEAD")? {
            let version = repo.version(&doc, &commit)?;
            println!(
                "{} {} {}",
                version.date,
                version.commit,
                version.document.sha256()
            );
        }
        Ok(())
    };
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => fail(why),
    }
}

pub struct DraftArgs<'a> {
    pub versions_repo: &'a Path,
    pub doc: &'a str,
    pub from: Option<&'a str>,
    pub to: &'a str,
    pub tags: &'a [PathBuf],
    pub no_tags: &'a [String],
    pub taxonomy: &'a Path,
    pub drafts: &'a Path,
}

pub fn draft(args: &DraftArgs<'_>) -> ExitCode {
    let defs = match definitions(args.taxonomy) {
        Ok(defs) => defs,
        Err(code) => return code,
    };
    let run = || -> Result<(draft::Draft, PathBuf), String> {
        let doc = DocId::new(args.doc).map_err(|err| err.to_string())?;
        let repo = VersionsRepo::open(args.versions_repo)?;
        let built = draft::build(
            &repo,
            &defs,
            &DraftInput {
                doc: &doc,
                from: args.from,
                to: args.to,
                tags: args.tags,
                no_tags_before: args.no_tags.iter().any(|s| s == "before"),
                no_tags_after: args.no_tags.iter().any(|s| s == "after"),
            },
        )?;
        let path = args.drafts.join(format!("{}.json", built.draft_id));
        write_new(&path, &to_json(&built))?;
        Ok((built, path))
    };
    let (built, path) = match run() {
        Ok(done) => done,
        Err(why) => return fail(why),
    };
    println!(
        "{}: {} ({}) to {} ({}): {} changes in tagged passages; written to {}",
        built.doc_id,
        &built.from.commit[..12],
        built.from.date,
        &built.to.commit[..12],
        built.to.date,
        built.changes.len(),
        path.display()
    );
    for change in &built.changes {
        println!("  {} {} {}", change.id, change.found(), change.tag);
    }
    if built.versions_between > 0 {
        println!(
            "note: {} recorded versions lie between these two and are not compared",
            built.versions_between
        );
    }
    for note in &built.notes {
        println!("note: {note}");
    }
    for (what, list) in [
        ("only in the earlier text", &built.untagged_removed),
        ("only in the later text", &built.untagged_added),
    ] {
        if !list.is_empty() {
            println!("check for a missed tag: {} sentences {what}", list.len());
            for sentence in list {
                // Other people's text: no control characters reach the terminal.
                let safe: String = sentence.chars().filter(|c| !c.is_control()).collect();
                println!("  {safe}");
            }
        }
    }
    println!("nothing is published until a person reviews it: nancy claims review-export");
    ExitCode::SUCCESS
}

pub fn review_export(drafts: &Path, out: &Path) -> ExitCode {
    let changes = match draft::load_dir(drafts) {
        Ok(changes) => changes,
        Err(why) => return fail(why),
    };
    if let Err(why) = write_new(out, &review::export(&changes)) {
        return fail(why);
    }
    println!("{} rows written to {}", changes.len(), out.display());
    println!(
        "for each row fill `decision` (publish or reject), `class`, `summary_en`, `summary_es` and `reviewer_role`; `case_slug` and `case_source_url` only for a documented connection. Do not edit the other columns."
    );
    ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------------------------
// nancy claims approve
// ---------------------------------------------------------------------------------------------

pub struct ApproveArgs<'a> {
    pub review: &'a Path,
    pub drafts: &'a Path,
    pub versions_repo: &'a Path,
    pub versions_url: &'a str,
    pub taxonomy: &'a Path,
    pub cases: &'a Path,
    pub entries: &'a Path,
    pub date: Option<&'a str>,
}

/// The permanent address of a document at a commit, on a GitHub-style host.
fn version_url(base: &str, commit: &str, doc: &str) -> String {
    let mut path = String::new();
    for byte in doc.bytes() {
        if byte.is_ascii_alphanumeric() || b"._-/".contains(&byte) {
            path.push(char::from(byte));
        } else {
            path.push_str(&format!("%{byte:02X}"));
        }
    }
    format!("{}/blob/{commit}/{path}.md", base.trim_end_matches('/'))
}

/// Make an entry, reading both versions again: the draft file is not trusted.
fn make_entry(
    row: &Approved,
    repo: &VersionsRepo,
    defs: &Definitions,
    cases: &Path,
    versions_url: &str,
    date: &str,
) -> Result<Entry, String> {
    let doc = DocId::new(&row.draft.doc_id).map_err(|err| err.to_string())?;
    if repo.history(&doc, &row.draft.to.commit)?[1..]
        .iter()
        .all(|c| *c != row.draft.from.commit)
    {
        return Err("the earlier version does not precede the later one".to_string());
    }
    let link =
        |reference: &super::draft::VersionRef, passage: Option<&str>| -> Result<Linked, String> {
            let version = repo.version(&doc, &reference.commit)?;
            if version.document.sha256() != reference.sha256
                || version.date != reference.date
                || passage.is_some_and(|p| !version.document.text().contains(p))
            {
                return Err("the draft does not match the versions repository".to_string());
            }
            Ok(Linked {
                version: reference.clone(),
                url: version_url(versions_url, &reference.commit, doc.as_str()),
            })
        };
    let from = link(&row.draft.from, row.change.before.as_deref())?;
    let to = link(&row.draft.to, row.change.after.as_deref())?;
    let related_case = match &row.case {
        None => None,
        Some((slug, source_url)) => {
            let loaded = case_loader::load_dir(cases);
            let title = loaded
                .cases
                .iter()
                .find(|c| c.case.slug.as_deref() == Some(slug))
                .and_then(|c| c.case.title.clone())
                .ok_or("case_slug is not a public case in the cases folder")?;
            Some(RelatedCase {
                slug: slug.clone(),
                title,
                source_url: source_url.clone(),
            })
        }
    };
    let tag = defs
        .tags
        .iter()
        .find(|t| t.id == row.change.tag)
        .ok_or("the tag is not defined")?;
    Ok(Entry {
        format: entry::ENTRY_FORMAT.to_string(),
        format_version: entry::FORMAT_VERSION,
        id: row.change.id.clone(),
        doc_id: row.draft.doc_id.clone(),
        tag: row.change.tag.clone(),
        tag_label: Bi {
            en: tag.label.en.clone(),
            es: tag.label.es.clone(),
        },
        class: row.class,
        from,
        to,
        versions_between: row.draft.versions_between,
        before: row.change.before.clone(),
        after: row.change.after.clone(),
        summary: row.summary.clone(),
        related_case,
        reviewer_role: row.reviewer_role.clone(),
        published_on: date.to_string(),
    })
}

pub fn approve(args: &ApproveArgs<'_>) -> ExitCode {
    if !is_https_url(args.versions_url) {
        return fail("--versions-url must be the https address of the public versions repository");
    }
    let defs = match definitions(args.taxonomy) {
        Ok(defs) => defs,
        Err(code) => return code,
    };
    let date = match day(args.date) {
        Ok(date) => date,
        Err(code) => return code,
    };
    let changes = match draft::load_dir(args.drafts) {
        Ok(changes) => changes,
        Err(why) => return fail(why),
    };
    let text = match crate::receipt::read_limited(args.review, 16 * 1024 * 1024)
        .map_err(|err| err.to_string())
        .and_then(|raw| String::from_utf8(raw).map_err(|_| "save it as CSV UTF-8".to_string()))
    {
        Ok(text) => text,
        Err(why) => return fail(format_args!("cannot read the review file: {why}")),
    };
    let existing = match entry::load_dir(args.entries, true) {
        Ok(existing) => existing,
        Err(issues) => {
            show_all(&issues);
            return ExitCode::from(1);
        }
    };
    let repo = match VersionsRepo::open(args.versions_repo) {
        Ok(repo) => repo,
        Err(why) => return fail(why),
    };
    let mut assessment = review::assess(&text, &changes, &defs);
    // Check every row before writing any file.
    let mut new = Vec::new();
    let mut already = 0;
    for row in &assessment.approved {
        match make_entry(row, &repo, &defs, args.cases, args.versions_url, &date) {
            Ok(made) => match existing.get(&made.id) {
                None => new.push(made),
                Some(before) => {
                    let same = Entry {
                        published_on: before.entry.published_on.clone(),
                        ..made
                    };
                    if same == before.entry {
                        already += 1;
                    } else {
                        assessment.problems.push(format!(
                            "line {}: this change is already published differently; use `nancy claims correct`",
                            row.line
                        ));
                    }
                }
            },
            Err(why) => assessment
                .problems
                .push(format!("line {}: {why}", row.line)),
        }
    }
    if !assessment.problems.is_empty() {
        show_all(&assessment.problems);
        eprintln!("nothing was published: fix the problems above first");
        return ExitCode::from(1);
    }
    for made in &new {
        let path = args.entries.join(format!("{}.json", made.id));
        if let Err(why) = write_new(&path, &to_json(made)) {
            return fail(why);
        }
    }
    println!(
        "{} entries approved, {already} already published, {} rejected, {} awaiting a decision",
        new.len(),
        assessment.rejected,
        assessment.undecided
    );
    ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------------------------
// nancy claims correct, build
// ---------------------------------------------------------------------------------------------

pub struct CorrectArgs<'a> {
    pub entries: &'a Path,
    pub id: &'a str,
    pub retract: bool,
    pub note_en: &'a str,
    pub note_es: &'a str,
    pub summary_en: Option<&'a str>,
    pub summary_es: Option<&'a str>,
    pub class: Option<&'a str>,
    pub role: &'a str,
    pub date: Option<&'a str>,
}

pub fn correct(args: &CorrectArgs<'_>) -> ExitCode {
    let date = match day(args.date) {
        Ok(date) => date,
        Err(code) => return code,
    };
    let entries = match entry::load_dir(args.entries, false) {
        Ok(entries) => entries,
        Err(issues) => {
            show_all(&issues);
            return ExitCode::from(1);
        }
    };
    let Some(published) = entries.get(args.id) else {
        return fail("there is no entry with that id");
    };
    let summary = match (args.summary_en, args.summary_es) {
        (None, None) => None,
        (Some(en), Some(es)) => Some(Bi {
            en: en.trim().to_string(),
            es: es.trim().to_string(),
        }),
        _ => return fail("give the new summary in both languages"),
    };
    let class = match args.class.map(ChangeClass::parse) {
        None => None,
        Some(Some(class)) => Some(class),
        Some(None) => return fail("unknown class"),
    };
    let correction = Correction {
        format: entry::CORRECTION_FORMAT.to_string(),
        format_version: entry::FORMAT_VERSION,
        entry_id: args.id.to_string(),
        number: u32::try_from(published.corrections.len() + 1).unwrap_or(u32::MAX),
        kind: if args.retract {
            CorrectionKind::Retraction
        } else {
            CorrectionKind::Correction
        },
        note: Bi {
            en: args.note_en.trim().to_string(),
            es: args.note_es.trim().to_string(),
        },
        summary,
        class,
        reviewer_role: args.role.to_string(),
        date,
    };
    if let Err(why) = check_correction(&correction, published) {
        return fail(why);
    }
    let path = args
        .entries
        .join(format!("{}.c{}.json", args.id, correction.number));
    if let Err(why) = write_new(&path, &to_json(&correction)) {
        return fail(why);
    }
    println!(
        "written to {}; run `nancy claims build` to publish it",
        path.display()
    );
    ExitCode::SUCCESS
}

pub fn build(entries: &Path, out: &Path, site_url: &str, contact: &str) -> ExitCode {
    if !is_https_url(site_url) {
        return fail("--site-url must be an https address");
    }
    let mail = contact.strip_prefix("mailto:").is_some_and(|address| {
        address.contains('@') && !address.chars().any(|c| c.is_whitespace() || c.is_control())
    });
    if !mail && !is_https_url(contact) {
        return fail("--contact must be an https or mailto address where errors are reported");
    }
    let published = match entry::load_dir(entries, false) {
        Ok(published) => published,
        Err(issues) => {
            show_all(&issues);
            eprintln!("nothing was built");
            return ExitCode::from(1);
        }
    };
    let config = SiteConfig {
        site_url: site_url.trim_end_matches('/').to_string(),
        contact: contact.to_string(),
    };
    if let Err(err) = std::fs::create_dir_all(out) {
        return fail(format_args!("cannot create {}: {err}", out.display()));
    }
    let files = site::render(&config, &published);
    for (name, content) in &files {
        if let Err(err) = std::fs::write(out.join(name), content) {
            return fail(format_args!("cannot write {name}: {err}"));
        }
    }
    println!(
        "{} entries; {} files written to {}. Nancy uploads nothing.",
        published.len(),
        files.len(),
        out.display()
    );
    ExitCode::SUCCESS
}
