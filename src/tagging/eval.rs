// SPDX-License-Identifier: AGPL-3.0-or-later
//! The gold set, precision and recall, and agreement (Patch 15, steps 1 and 4).
//!
//! **Gold set.** A person labels policies by hand, in a JSON file, giving for each document the tags
//! and the quote of each passage. Nancy locates the quotes in the text and computes offsets, so the
//! labeller never counts characters, and a quote that is not in the text is an error, not a guess.
//! The patch asks for the same documents to be labelled twice, a few days apart: two gold files.
//!
//! **Evaluation** compares what a model *proposed* (before any review) with the gold set, per run
//! setting (model, version, hosting, prompt, definitions) and per language. It is the number a
//! reader needs to judge how much to trust a proposal, and how much review work the model costs:
//! each false positive is a row a reviewer rejects, each false negative a passage nobody was shown.
//! It is not the accuracy of the published tags, which a reviewer has checked: those are the accepted
//! and corrected rows.
//!
//! **Matching.** A proposal matches a gold passage when the tag is the same and the two spans overlap
//! by at least half of their union (intersection over union, 0.5). Each passage matches at most one
//! other: pairs are taken best first. A looser rule would count a model that tags a whole page as
//! right about everything in it; a stricter one would count a passage that differs by a clause as
//! wrong. The threshold is printed with every report.
//!
//! **Agreement** between two gold files (the same person twice, or two people) is reported two ways:
//! how often the passages match, per tag, and Cohen's kappa over "does this document carry this
//! tag", which corrects for the agreement two labellers would reach by chance. A kappa is undefined
//! when one labeller said the same thing about every pair, and Nancy says so instead of printing 1.0.
//!
//! Nothing here invents a number: with nothing to count, a ratio is "n/a".

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use serde::Deserialize;

use super::definitions::Definitions;
use super::proposal::{echo, Hosting, ProposalFile, RunKey};
use super::text::{is_sha256_hex, DocId, Versions};
use super::Language;

pub const GOLD_FORMAT: &str = "nancy-clause-gold";
pub const GOLD_FORMAT_VERSION: u32 = 1;

/// Spans match when intersection over union is at least this.
pub const MATCH_THRESHOLD: f64 = 0.5;

pub const MAX_GOLD_BYTES: usize = 4 * 1024 * 1024;

// ---------------------------------------------------------------------------------------------
// Gold files
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawGold {
    format: String,
    format_version: u32,
    /// A role (`maintainer`, `lawyer`...) or free text such as "first pass"; informational only.
    #[serde(default)]
    note: Option<String>,
    documents: Vec<RawDoc>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDoc {
    doc_id: String,
    language: Language,
    text_sha256: String,
    tags: Vec<RawTag>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTag {
    tag: String,
    quote: String,
}

/// One hand-labelled passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldTag {
    pub tag: String,
    pub span: (usize, usize),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GoldDoc {
    pub doc_id: String,
    pub language: Language,
    pub text_sha256: String,
    pub tags: Vec<GoldTag>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gold {
    pub note: Option<String>,
    pub documents: Vec<GoldDoc>,
}

/// Read a gold file and locate every quote in the text it names. All problems are returned.
pub fn load_gold(
    raw: &[u8],
    versions: &mut Versions<'_>,
    defs: &Definitions,
) -> Result<Gold, Vec<String>> {
    let parsed: RawGold =
        serde_json::from_slice(raw).map_err(|err| vec![format!("not a gold file: {err}")])?;
    if parsed.format != GOLD_FORMAT || parsed.format_version != GOLD_FORMAT_VERSION {
        return Err(vec![format!(
            "not a {GOLD_FORMAT} file of version {GOLD_FORMAT_VERSION}"
        )]);
    }
    if parsed.documents.is_empty() {
        return Err(vec!["the gold file has no documents".to_string()]);
    }

    let mut issues = Vec::new();
    let mut documents = Vec::new();
    let mut seen = BTreeSet::new();
    for doc in parsed.documents {
        let id = match DocId::new(&doc.doc_id) {
            Ok(id) => id,
            Err(err) => {
                issues.push(format!("`{}`: {err}", doc.doc_id.escape_debug()));
                continue;
            }
        };
        if !seen.insert(id.to_string()) {
            issues.push(format!("{id}: listed twice"));
            continue;
        }
        if !is_sha256_hex(&doc.text_sha256) {
            issues.push(format!(
                "{id}: text_sha256 is not 64 lowercase hex characters"
            ));
            continue;
        }
        let document = match versions.get(&id) {
            Ok(document) => document,
            Err(why) => {
                issues.push(why.to_string());
                continue;
            }
        };
        if document.sha256() != doc.text_sha256 {
            issues.push(format!(
                "{id}: the text in the versions folder is not the one this gold file was labelled on (its hash is {}, the file says {}); labels apply to one exact text",
                document.sha256(),
                doc.text_sha256
            ));
            continue;
        }
        let mut tags = Vec::new();
        let mut ok = true;
        for tag in doc.tags {
            if !defs.has(&tag.tag) {
                issues.push(format!("{id}: {} is not a clause tag", echo(&tag.tag)));
                ok = false;
                continue;
            }
            match document.locate(&tag.quote) {
                Ok(span) => tags.push(GoldTag { tag: tag.tag, span }),
                Err(why) => {
                    issues.push(format!("{id}: a `{}` quote: {why}", tag.tag));
                    ok = false;
                }
            }
        }
        if ok {
            tags.sort_by(|a, b| (a.span, &a.tag).cmp(&(b.span, &b.tag)));
            tags.dedup();
            documents.push(GoldDoc {
                doc_id: id.to_string(),
                language: doc.language,
                text_sha256: doc.text_sha256,
                tags,
            });
        }
    }
    if issues.is_empty() {
        documents.sort_by(|a, b| a.doc_id.cmp(&b.doc_id));
        Ok(Gold {
            note: parsed.note,
            documents,
        })
    } else {
        Err(issues)
    }
}

// ---------------------------------------------------------------------------------------------
// Matching
// ---------------------------------------------------------------------------------------------

/// Intersection over union of two half-open spans, 0 when they do not overlap.
pub fn overlap(a: (usize, usize), b: (usize, usize)) -> f64 {
    let intersection = a.1.min(b.1).saturating_sub(a.0.max(b.0));
    let union = a.1.max(b.1) - a.0.min(b.0);
    if intersection == 0 || union == 0 {
        0.0
    } else {
        intersection as f64 / union as f64
    }
}

/// How many spans of `a` can be paired with a distinct span of `b` at the match threshold. Pairs
/// are taken best first, so a long span never uses up the partner of a better short one.
pub fn matches(a: &[(usize, usize)], b: &[(usize, usize)]) -> usize {
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, &x) in a.iter().enumerate() {
        for (j, &y) in b.iter().enumerate() {
            let score = overlap(x, y);
            if score >= MATCH_THRESHOLD {
                pairs.push((score, i, j));
            }
        }
    }
    pairs.sort_by(|p, q| q.0.total_cmp(&p.0).then(p.1.cmp(&q.1)).then(p.2.cmp(&q.2)));
    let (mut used_a, mut used_b) = (BTreeSet::new(), BTreeSet::new());
    let mut count = 0;
    for (_, i, j) in pairs {
        if used_a.insert(i) && used_b.insert(j) {
            count += 1;
        }
    }
    count
}

/// `numerator / denominator`, or `None` when there is nothing to divide by.
pub fn ratio(numerator: usize, denominator: usize) -> Option<f64> {
    (denominator > 0).then(|| numerator as f64 / denominator as f64)
}

fn percent(value: Option<f64>) -> String {
    value.map_or("n/a".to_string(), |v| format!("{:.1}%", v * 100.0))
}

// ---------------------------------------------------------------------------------------------
// Evaluation
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Counts {
    /// Proposals that match a gold passage.
    pub tp: usize,
    /// Proposals that match none.
    pub fp: usize,
    /// Gold passages no proposal matches.
    pub fn_: usize,
}

impl Counts {
    pub fn precision(&self) -> Option<f64> {
        ratio(self.tp, self.tp + self.fp)
    }

    pub fn recall(&self) -> Option<f64> {
        ratio(self.tp, self.tp + self.fn_)
    }

    fn add(&mut self, other: Counts) {
        self.tp += other.tp;
        self.fp += other.fp;
        self.fn_ += other.fn_;
    }
}

/// How one run setting did on the documents it covered, in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub key: RunKey,
    pub language: Language,
    /// Gold documents (in this language) the setting has a run for.
    pub covered: usize,
    /// Gold documents in this language.
    pub in_gold: usize,
    pub total: Counts,
    pub per_tag: BTreeMap<String, Counts>,
    /// Entries of the model's answers kept as proposals, and entries thrown away at import.
    pub kept_entries: usize,
    pub rejected_entries: usize,
}

#[derive(Debug, Default)]
pub struct Evaluation {
    pub reports: Vec<Report>,
    pub problems: Vec<String>,
    pub notes: Vec<String>,
}

/// Compare the proposals of every run with the gold set.
pub fn evaluate(gold: &Gold, files: &[ProposalFile], defs: &Definitions) -> Evaluation {
    let mut out = Evaluation::default();
    let gold_docs: BTreeMap<&str, &GoldDoc> = gold
        .documents
        .iter()
        .map(|doc| (doc.doc_id.as_str(), doc))
        .collect();

    // run setting -> document -> the run's proposals
    let mut by_key: BTreeMap<RunKey, BTreeMap<&str, &ProposalFile>> = BTreeMap::new();
    let mut outside = 0;
    for file in files {
        let Some(doc) = gold_docs.get(file.doc_id.as_str()) else {
            outside += 1;
            continue;
        };
        if file.text_sha256 != doc.text_sha256 {
            out.problems.push(format!(
                "run {}: made on another text of {} than the one the gold set was labelled on; it is not counted",
                file.run_id, file.doc_id
            ));
            continue;
        }
        if file.language != doc.language {
            out.problems.push(format!(
                "run {}: made in {} but the gold set says {} is {}; it is not counted",
                file.run_id, file.language, file.doc_id, doc.language
            ));
            continue;
        }
        let slot = by_key.entry(file.run.key()).or_default();
        if let Some(first) = slot.get(file.doc_id.as_str()) {
            out.problems.push(format!(
                "runs {} and {} have the same settings on {}; only the first is counted. Keep one run per setting and document, or change the model version.",
                first.run_id, file.run_id, file.doc_id
            ));
            continue;
        }
        slot.insert(file.doc_id.as_str(), file);
    }
    if outside > 0 {
        out.notes.push(format!(
            "{outside} runs are on documents outside the gold set and are not counted"
        ));
    }

    for (key, docs) in &by_key {
        for language in [Language::En, Language::Es] {
            let in_gold: Vec<&GoldDoc> = gold
                .documents
                .iter()
                .filter(|doc| doc.language == language)
                .collect();
            let covered: Vec<(&GoldDoc, &ProposalFile)> = in_gold
                .iter()
                .filter_map(|doc| docs.get(doc.doc_id.as_str()).map(|file| (*doc, *file)))
                .collect();
            if covered.is_empty() {
                continue;
            }
            let mut report = Report {
                key: key.clone(),
                language,
                covered: covered.len(),
                in_gold: in_gold.len(),
                total: Counts::default(),
                per_tag: defs
                    .ids()
                    .into_iter()
                    .map(|id| (id.to_string(), Counts::default()))
                    .collect(),
                kept_entries: 0,
                rejected_entries: 0,
            };
            for (doc, file) in covered {
                report.kept_entries += file.proposals.len();
                report.rejected_entries += file.rejected_at_import.len();
                for id in defs.ids() {
                    let proposed: Vec<(usize, usize)> = file
                        .proposals
                        .iter()
                        .filter(|p| p.tag == id)
                        .map(|p| (p.start, p.end))
                        .collect();
                    let labelled: Vec<(usize, usize)> = doc
                        .tags
                        .iter()
                        .filter(|t| t.tag == id)
                        .map(|t| t.span)
                        .collect();
                    let tp = matches(&proposed, &labelled);
                    let counts = Counts {
                        tp,
                        fp: proposed.len() - tp,
                        fn_: labelled.len() - tp,
                    };
                    report.total.add(counts);
                    report
                        .per_tag
                        .entry(id.to_string())
                        .or_default()
                        .add(counts);
                }
            }
            out.reports.push(report);
        }
    }
    out
}

fn hosting_word(hosting: Hosting) -> &'static str {
    hosting.as_str()
}

/// The evaluation as Markdown, for `docs/tagging-evaluation.md`. States its own limits.
pub fn render_evaluation(evaluation: &Evaluation, gold: &Gold, defs: &Definitions) -> String {
    let mut out = String::new();
    let words: usize = gold.documents.iter().map(|d| d.tags.len()).sum();
    let _ = writeln!(
        out,
        "Gold set: {} documents ({} English, {} Spanish), {words} hand-labelled passages. \
         A proposal matches a gold passage when the tag is the same and the spans overlap by at \
         least {:.0}% of their union; each passage matches at most one other. These are the model's \
         proposals **before** human review.\n",
        gold.documents.len(),
        gold.documents.iter().filter(|d| d.language == Language::En).count(),
        gold.documents.iter().filter(|d| d.language == Language::Es).count(),
        MATCH_THRESHOLD * 100.0
    );
    if evaluation.reports.is_empty() {
        out.push_str("No runs matched the gold set, so there are no numbers to report.\n");
    }
    for report in &evaluation.reports {
        let key = &report.key;
        let _ = writeln!(
            out,
            "### {} {} ({}), {}\n",
            key.model,
            key.model_version,
            hosting_word(key.hosting),
            report.language.name()
        );
        let _ = writeln!(
            out,
            "Prompt `{}`, definitions `{}`. Documents covered: {} of {} in this language. \
             Entries thrown away at import (unknown tag, quote not in the text or not unique): \
             {} of {}.\n",
            &key.prompt_sha256[..12],
            &key.definitions_sha256[..12],
            report.covered,
            report.in_gold,
            report.rejected_entries,
            report.rejected_entries + report.kept_entries
        );
        out.push_str("| Tag | Precision | Recall | Right | Wrong (to reject) | Missed |\n|---|---|---|---|---|---|\n");
        let row = |out: &mut String, name: &str, c: &Counts| {
            let _ = writeln!(
                out,
                "| {name} | {} | {} | {} | {} | {} |",
                percent(c.precision()),
                percent(c.recall()),
                c.tp,
                c.fp,
                c.fn_
            );
        };
        for id in defs.ids() {
            if let Some(counts) = report.per_tag.get(id) {
                row(&mut out, id, counts);
            }
        }
        row(&mut out, "**all tags**", &report.total);
        out.push('\n');
    }
    for problem in &evaluation.problems {
        let _ = writeln!(out, "- Problem: {problem}");
    }
    for note in &evaluation.notes {
        let _ = writeln!(out, "- Note: {note}");
    }
    out
}

// ---------------------------------------------------------------------------------------------
// Agreement
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq)]
pub struct TagAgreement {
    pub first: usize,
    pub second: usize,
    /// Passages that match between the two.
    pub matched: usize,
}

impl TagAgreement {
    /// `2 * matched / (first + second)`: 1 when the two labellings are the same.
    pub fn passage_agreement(&self) -> Option<f64> {
        ratio(2 * self.matched, self.first + self.second)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Agreement {
    pub documents: usize,
    pub per_tag: BTreeMap<String, TagAgreement>,
    pub total: TagAgreement,
    /// Document by tag pairs, both said yes, only the first, only the second, neither.
    pub presence: [usize; 4],
}

impl Agreement {
    /// Cohen's kappa over "does this document carry this tag". `None` when it is undefined.
    pub fn kappa(&self) -> Option<f64> {
        let [yes_yes, only_first, only_second, neither] = self.presence.map(|n| n as f64);
        let n = yes_yes + only_first + only_second + neither;
        if n == 0.0 {
            return None;
        }
        let observed = (yes_yes + neither) / n;
        let first_yes = (yes_yes + only_first) / n;
        let second_yes = (yes_yes + only_second) / n;
        let chance = first_yes * second_yes + (1.0 - first_yes) * (1.0 - second_yes);
        if (1.0 - chance).abs() < f64::EPSILON {
            None
        } else {
            Some((observed - chance) / (1.0 - chance))
        }
    }
}

/// Compare two gold files on the documents both label, on the same text. Documents only one of them
/// has are returned in the second value.
pub fn agreement(
    first: &Gold,
    second: &Gold,
    defs: &Definitions,
) -> Result<(Agreement, Vec<String>), String> {
    let second_docs: BTreeMap<&str, &GoldDoc> = second
        .documents
        .iter()
        .map(|d| (d.doc_id.as_str(), d))
        .collect();
    let mut result = Agreement {
        documents: 0,
        per_tag: defs
            .ids()
            .into_iter()
            .map(|id| {
                (
                    id.to_string(),
                    TagAgreement {
                        first: 0,
                        second: 0,
                        matched: 0,
                    },
                )
            })
            .collect(),
        total: TagAgreement {
            first: 0,
            second: 0,
            matched: 0,
        },
        presence: [0; 4],
    };
    let mut only_one = Vec::new();
    for a in &first.documents {
        let Some(b) = second_docs.get(a.doc_id.as_str()) else {
            only_one.push(format!("{}: only in the first file", a.doc_id));
            continue;
        };
        if a.text_sha256 != b.text_sha256 {
            return Err(format!(
                "{}: the two files were labelled on different texts; agreement is only meaningful on the same text",
                a.doc_id
            ));
        }
        result.documents += 1;
        for id in defs.ids() {
            let spans = |doc: &GoldDoc| -> Vec<(usize, usize)> {
                doc.tags
                    .iter()
                    .filter(|t| t.tag == id)
                    .map(|t| t.span)
                    .collect()
            };
            let (x, y) = (spans(a), spans(b));
            let m = matches(&x, &y);
            for target in [result.per_tag.get_mut(id), Some(&mut result.total)]
                .into_iter()
                .flatten()
            {
                target.first += x.len();
                target.second += y.len();
                target.matched += m;
            }
            let cell = match (!x.is_empty(), !y.is_empty()) {
                (true, true) => 0,
                (true, false) => 1,
                (false, true) => 2,
                (false, false) => 3,
            };
            result.presence[cell] += 1;
        }
    }
    let first_docs: BTreeSet<&str> = first.documents.iter().map(|d| d.doc_id.as_str()).collect();
    for b in &second.documents {
        if !first_docs.contains(b.doc_id.as_str()) {
            only_one.push(format!("{}: only in the second file", b.doc_id));
        }
    }
    if result.documents == 0 {
        return Err("the two files have no document in common".to_string());
    }
    Ok((result, only_one))
}

pub fn render_agreement(agreement: &Agreement, only_one: &[String], defs: &Definitions) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "Agreement on {} documents. Passages match when the tag is the same and the spans overlap by at least {:.0}% of their union.\n",
        agreement.documents,
        MATCH_THRESHOLD * 100.0
    );
    out.push_str("| Tag | First labelling | Second labelling | Matching | Passage agreement |\n|---|---|---|---|---|\n");
    for id in defs.ids() {
        if let Some(t) = agreement.per_tag.get(id) {
            let _ = writeln!(
                out,
                "| {id} | {} | {} | {} | {} |",
                t.first,
                t.second,
                t.matched,
                percent(t.passage_agreement())
            );
        }
    }
    let t = &agreement.total;
    let _ = writeln!(
        out,
        "| **all tags** | {} | {} | {} | {} |\n",
        t.first,
        t.second,
        t.matched,
        percent(t.passage_agreement())
    );
    let [yy, yn, ny, nn] = agreement.presence;
    let _ = writeln!(
        out,
        "Does a document carry a tag? Both yes {yy}; only the first {yn}; only the second {ny}; both no {nn}. Cohen's kappa: {}.",
        agreement.kappa().map_or(
            "undefined (one labelling said the same thing for every document and tag)".to_string(),
            |k| format!("{k:.2}")
        )
    );
    for line in only_one {
        let _ = writeln!(out, "- Not compared: {line}");
    }
    out
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::tagging::proposal::{import, ImportInput};
    use crate::tagging::text::Document;

    const PROMPT: &str = "2222222222222222222222222222222222222222222222222222222222222222";
    const TEXT: &str = "We never sell your data. You can ask us to delete your account. We may share data with partners.";

    fn defs() -> Definitions {
        Definitions::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/v0")).unwrap()
    }

    fn setup() -> (tempfile::TempDir, Document) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("Example")).unwrap();
        std::fs::write(dir.path().join("Example/Policy.md"), TEXT).unwrap();
        (dir, Document::from_bytes(TEXT.as_bytes().to_vec()).unwrap())
    }

    fn gold_json(sha: &str, tags: &[(&str, &str)]) -> String {
        let tags: Vec<String> = tags
            .iter()
            .map(|(t, q)| format!(r#"{{"tag":"{t}","quote":"{q}"}}"#))
            .collect();
        format!(
            r#"{{"format":"{GOLD_FORMAT}","format_version":1,"documents":[{{"doc_id":"Example/Policy","language":"en","text_sha256":"{sha}","tags":[{}]}}]}}"#,
            tags.join(",")
        )
    }

    fn load(dir: &Path, json: &str) -> Result<Gold, Vec<String>> {
        let mut versions = Versions::new(dir);
        load_gold(json.as_bytes(), &mut versions, &defs())
    }

    fn proposals(document: &Document, model_version: &str, answer: &str) -> ProposalFile {
        import(
            &ImportInput {
                doc_id: DocId::new("Example/Policy").unwrap(),
                language: Language::En,
                document,
                model_output: answer.as_bytes(),
                model: "m",
                model_version,
                hosting: Hosting::Local,
                run_date: "2026-12-03",
                prompt_sha256: PROMPT,
            },
            &defs(),
        )
        .unwrap()
    }

    #[test]
    fn spans_overlap_by_intersection_over_union() {
        assert_eq!(overlap((0, 10), (0, 10)), 1.0);
        assert_eq!(overlap((0, 10), (10, 20)), 0.0);
        assert_eq!(overlap((0, 10), (5, 15)), 5.0 / 15.0);
        assert_eq!(overlap((0, 10), (2, 8)), 0.6);
    }

    #[test]
    fn each_passage_is_matched_at_most_once_and_best_first() {
        // One long proposal covers two gold passages; it can claim only one of them.
        // Overlap with each is exactly 0.5, which meets "at least half", but it can pair only once.
        assert_eq!(matches(&[(0, 20)], &[(0, 10), (10, 20)]), 1);
        assert_eq!(matches(&[(0, 12)], &[(0, 10), (10, 20)]), 1);
        assert_eq!(matches(&[(0, 9)], &[(0, 20)]), 0, "9 of 20 is under half");
        // The better pair is taken first, so the second proposal still finds a partner.
        assert_eq!(matches(&[(0, 10), (0, 8)], &[(0, 10), (0, 8)]), 2);
        assert_eq!(
            matches(&[(0, 10), (0, 10)], &[(0, 10)]),
            1,
            "a duplicate does not match twice"
        );
    }

    #[test]
    fn a_gold_file_is_located_and_refused_when_it_does_not_fit_the_text() {
        let (dir, document) = setup();
        let sha = document.sha256();
        let gold = load(
            dir.path(),
            &gold_json(
                sha,
                &[("deletion_rights", "You can ask us to delete your account.")],
            ),
        )
        .unwrap();
        assert_eq!(gold.documents[0].tags[0].span, (25, 63));

        for (json, want) in [
            (
                gold_json(sha, &[("deletion_rights", "Not in the text.")]),
                "not in the text",
            ),
            (
                gold_json(sha, &[("made_up", "We never sell your data.")]),
                "not a clause tag",
            ),
            (gold_json(&"0".repeat(64), &[]), "labelled on"),
            (gold_json("short", &[]), "64 lowercase hex"),
        ] {
            let issues = load(dir.path(), &json).unwrap_err().join("\n");
            assert!(issues.contains(want), "{want}: {issues}");
        }
        assert!(load(dir.path(), "{}").is_err());
    }

    #[test]
    fn precision_and_recall_count_right_wrong_and_missed() {
        let (dir, document) = setup();
        let gold = load(
            dir.path(),
            &gold_json(
                document.sha256(),
                &[
                    ("sale_or_sharing", "We never sell your data."),
                    ("deletion_rights", "You can ask us to delete your account."),
                    ("sale_or_sharing", "We may share data with partners."),
                ],
            ),
        )
        .unwrap();
        // Right, right, and one wrong (a tag the gold set does not have there); one gold passage missed.
        let file = proposals(
            &document,
            "1",
            r#"{"tags":[
                {"tag":"sale_or_sharing","quote":"We never sell your data."},
                {"tag":"deletion_rights","quote":"You can ask us to delete your account."},
                {"tag":"model_training","quote":"We may share data with partners."},
                {"tag":"made_up","quote":"We never sell your data."}
            ]}"#,
        );
        let evaluation = evaluate(&gold, &[file], &defs());
        assert!(evaluation.problems.is_empty());
        let report = &evaluation.reports[0];
        assert_eq!((report.covered, report.in_gold), (1, 1));
        assert_eq!(
            report.total,
            Counts {
                tp: 2,
                fp: 1,
                fn_: 1
            }
        );
        assert_eq!(
            report.per_tag["sale_or_sharing"],
            Counts {
                tp: 1,
                fp: 0,
                fn_: 1
            }
        );
        assert_eq!(
            report.per_tag["model_training"],
            Counts {
                tp: 0,
                fp: 1,
                fn_: 0
            }
        );
        assert_eq!(report.rejected_entries, 1);
        assert!((report.total.precision().unwrap() - 2.0 / 3.0).abs() < 1e-9);
        assert!((report.total.recall().unwrap() - 2.0 / 3.0).abs() < 1e-9);

        let text = render_evaluation(&evaluation, &gold, &defs());
        assert!(
            text.contains("| sale_or_sharing | 100.0% | 50.0% | 1 | 0 | 1 |"),
            "{text}"
        );
        assert!(
            text.contains("| anonymisation_claim | n/a | n/a | 0 | 0 | 0 |"),
            "{text}"
        );
        assert!(text.contains("1 of 4"), "{text}");
    }

    #[test]
    fn runs_on_another_text_or_repeated_settings_are_not_counted() {
        let (dir, document) = setup();
        let gold = load(dir.path(), &gold_json(document.sha256(), &[])).unwrap();
        let other = Document::from_bytes(b"A different text.".to_vec()).unwrap();
        let wrong_text = ProposalFile {
            doc_id: "Example/Policy".into(),
            ..proposals(&other, "1", r#"{"tags":[]}"#)
        };
        let a = proposals(&document, "1", r#"{"tags":[]}"#);
        let b = proposals(&document, "1", r#"{"tags": []}"#);
        assert_ne!(a.run_id, b.run_id);
        let evaluation = evaluate(&gold, &[wrong_text, a, b], &defs());
        assert_eq!(evaluation.reports.len(), 1);
        let problems = evaluation.problems.join("\n");
        assert!(problems.contains("another text"), "{problems}");
        assert!(problems.contains("same settings"), "{problems}");
    }

    #[test]
    fn two_settings_are_reported_separately() {
        let (dir, document) = setup();
        let gold = load(dir.path(), &gold_json(document.sha256(), &[])).unwrap();
        let evaluation = evaluate(
            &gold,
            &[
                proposals(&document, "1", r#"{"tags":[]}"#),
                proposals(&document, "2", r#"{"tags":[]}"#),
            ],
            &defs(),
        );
        assert_eq!(evaluation.reports.len(), 2);
    }

    #[test]
    fn no_runs_means_no_numbers() {
        let (dir, document) = setup();
        let gold = load(dir.path(), &gold_json(document.sha256(), &[])).unwrap();
        let text = render_evaluation(&evaluate(&gold, &[], &defs()), &gold, &defs());
        assert!(text.contains("no numbers to report"));
    }

    #[test]
    fn agreement_counts_matching_passages_and_kappa() {
        let (dir, document) = setup();
        let sha = document.sha256();
        let first = load(
            dir.path(),
            &gold_json(
                sha,
                &[
                    ("sale_or_sharing", "We never sell your data."),
                    ("deletion_rights", "You can ask us to delete your account."),
                ],
            ),
        )
        .unwrap();
        let second = load(
            dir.path(),
            &gold_json(
                sha,
                &[
                    ("sale_or_sharing", "We never sell your data."),
                    ("model_training", "We may share data with partners."),
                ],
            ),
        )
        .unwrap();
        let (result, only_one) = agreement(&first, &second, &defs()).unwrap();
        assert!(only_one.is_empty());
        assert_eq!(
            result.total,
            TagAgreement {
                first: 2,
                second: 2,
                matched: 1
            }
        );
        assert_eq!(result.total.passage_agreement(), Some(0.5));
        // 8 tags on 1 document: both yes 1, first only 1, second only 1, both no 5.
        assert_eq!(result.presence, [1, 1, 1, 5]);
        let kappa = result.kappa().unwrap();
        // observed 6/8, chance 0.25*0.25 + 0.75*0.75 = 0.625, kappa = (0.75-0.625)/0.375
        assert!((kappa - 1.0 / 3.0).abs() < 1e-9, "{kappa}");
    }

    #[test]
    fn kappa_is_undefined_when_nothing_varies_and_one_when_the_labellings_are_the_same() {
        let (dir, document) = setup();
        let empty = load(dir.path(), &gold_json(document.sha256(), &[])).unwrap();
        let (result, _) = agreement(&empty, &empty, &defs()).unwrap();
        assert_eq!(result.kappa(), None);
        let text = render_agreement(&result, &[], &defs());
        assert!(text.contains("undefined"), "{text}");

        let labelled = load(
            dir.path(),
            &gold_json(
                document.sha256(),
                &[("sale_or_sharing", "We never sell your data.")],
            ),
        )
        .unwrap();
        let (same, _) = agreement(&labelled, &labelled, &defs()).unwrap();
        assert_eq!(same.kappa(), Some(1.0));
        assert_eq!(same.total.passage_agreement(), Some(1.0));
    }

    #[test]
    fn agreement_refuses_different_texts_and_disjoint_sets() {
        let (dir, document) = setup();
        let a = load(dir.path(), &gold_json(document.sha256(), &[])).unwrap();
        let mut b = a.clone();
        b.documents[0].text_sha256 = "0".repeat(64);
        assert!(agreement(&a, &b, &defs())
            .unwrap_err()
            .contains("different texts"));
        let mut c = a.clone();
        c.documents[0].doc_id = "Other/Policy".into();
        assert!(agreement(&a, &c, &defs())
            .unwrap_err()
            .contains("no document in common"));
    }
}
