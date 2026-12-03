// SPDX-License-Identifier: AGPL-3.0-or-later
//! Runs and proposals (Patch 15, step 3): what a model said about one version of one document, and
//! which model, prompt and definitions said it.
//!
//! A person runs the model (Nancy has no network code) and gives Nancy its answer as a file. The
//! answer is a list of `{tag, quote}` pairs. [`import`] checks each pair against the text and keeps
//! the ones that hold: a known tag, and a quote that is in the text exactly once, from which Nancy
//! computes the character offsets itself, because models count characters badly. What it throws away
//! it counts and says why, so a failure rate is never hidden (the evaluation reports it).
//!
//! The result is one [`ProposalFile`] per run: a JSON file named by its `run_id`, which is derived
//! from everything that went in, so the same model output on the same text always has the same id and
//! a different one never collides.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::definitions::Definitions;
use super::text::{is_sha256_hex, sha256_hex, DocId, Document};
use super::Language;
use crate::taxonomy::validate::is_snake_case;

pub const FORMAT: &str = "nancy-clause-proposals";
pub const FORMAT_VERSION: u32 = 1;

/// The most entries a model answer may hold. A policy does not have more clauses than this.
pub const MAX_ENTRIES: usize = 1_000;

/// The largest model answer read, in bytes.
pub const MAX_OUTPUT_BYTES: usize = 1024 * 1024;

/// Where the model ran. A hosted model sees the policy text, which is public (red line 12 allows
/// that for tagging, with the model and prompt recorded), and never anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hosting {
    Local,
    Hosted,
}

impl Hosting {
    pub fn as_str(self) -> &'static str {
        match self {
            Hosting::Local => "local",
            Hosting::Hosted => "hosted",
        }
    }
}

impl std::str::FromStr for Hosting {
    type Err = String;

    fn from_str(text: &str) -> Result<Hosting, String> {
        match text {
            "local" => Ok(Hosting::Local),
            "hosted" => Ok(Hosting::Hosted),
            _ => Err(
                "hosting is `local` (an open-weight model on your own machine) or `hosted`".into(),
            ),
        }
    }
}

/// What produced a set of proposals, without the date: everything a person needs to repeat or to
/// question a run, and what two runs must share to be counted together in an evaluation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RunKey {
    pub model: String,
    pub model_version: String,
    pub hosting: Hosting,
    pub prompt_sha256: String,
    pub definitions_sha256: String,
}

/// A run as written in a proposals file: the fields of a [`RunKey`] and the day it happened.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Run {
    /// The model's name, as the person running it calls it.
    pub model: String,
    /// Its version, build or quantisation: whatever tells two builds of "the same" model apart.
    pub model_version: String,
    pub hosting: Hosting,
    /// SHA-256 of the prompt template file.
    pub prompt_sha256: String,
    /// SHA-256 of `clause_tags.yaml`.
    pub definitions_sha256: String,
    /// `YYYY-MM-DD`.
    pub run_date: String,
}

impl Run {
    pub fn key(&self) -> RunKey {
        RunKey {
            model: self.model.clone(),
            model_version: self.model_version.clone(),
            hosting: self.hosting,
            prompt_sha256: self.prompt_sha256.clone(),
            definitions_sha256: self.definitions_sha256.clone(),
        }
    }
}

/// One proposed tag: a passage, as offsets and as the exact quote.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Proposal {
    pub start: usize,
    pub end: usize,
    pub tag: String,
    pub quote: String,
}

/// Everything one run said about one version of one document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProposalFile {
    pub format: String,
    pub format_version: u32,
    /// 16 hex characters derived from the inputs; also the file's name.
    pub run_id: String,
    pub doc_id: String,
    pub language: Language,
    /// SHA-256 of the exact text the model was shown.
    pub text_sha256: String,
    pub run: Run,
    pub proposals: Vec<Proposal>,
    /// Why each entry of the model's answer that was not kept was thrown away.
    pub rejected_at_import: Vec<String>,
}

/// Why an import or a load failed as a whole.
#[derive(Debug)]
pub enum ProposalError {
    /// The model's answer is not JSON of the expected shape.
    BadOutput(String),
    /// A field of the run is unusable.
    BadRun(String),
    /// A proposals file is malformed.
    BadFile(String),
}

impl fmt::Display for ProposalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProposalError::BadOutput(why)
            | ProposalError::BadRun(why)
            | ProposalError::BadFile(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ProposalError {}

fn clean_label(what: &str, value: &str) -> Result<String, ProposalError> {
    let value = value.trim();
    if value.is_empty() || value.chars().count() > 100 || value.chars().any(char::is_control) {
        return Err(ProposalError::BadRun(format!(
            "{what} must be 1 to 100 characters with no control characters"
        )));
    }
    Ok(value.to_string())
}

fn check_date(value: &str) -> Result<(), ProposalError> {
    let bytes = value.as_bytes();
    let digits = |range: std::ops::Range<usize>| -> Option<u32> {
        let part = value.get(range)?;
        if part.bytes().all(|b| b.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let ok = bytes.len() == 10
        && bytes[4] == b'-'
        && bytes[7] == b'-'
        && digits(0..4).is_some_and(|y| y >= 2000)
        && digits(5..7).is_some_and(|m| (1..=12).contains(&m))
        && digits(8..10).is_some_and(|d| (1..=31).contains(&d));
    if ok {
        Ok(())
    } else {
        Err(ProposalError::BadRun(
            "the run date must be YYYY-MM-DD".to_string(),
        ))
    }
}

/// Today's date, UTC, as `YYYY-MM-DD`.
pub fn today() -> Result<String, ProposalError> {
    let now = crate::ledger::Timestamp::now()
        .map_err(|_| ProposalError::BadRun("the system clock is out of range".to_string()))?;
    Ok(now.to_string().chars().take(10).collect())
}

/// What `import` is given.
pub struct ImportInput<'a> {
    pub doc_id: DocId,
    pub language: Language,
    pub document: &'a Document,
    /// The model's answer, as it came.
    pub model_output: &'a [u8],
    pub model: &'a str,
    pub model_version: &'a str,
    pub hosting: Hosting,
    pub run_date: &'a str,
    pub prompt_sha256: &'a str,
}

#[derive(Deserialize)]
struct Answer {
    tags: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    tag: Option<String>,
    quote: Option<String>,
}

/// Models often wrap their JSON in a code fence or a sentence. Try the answer as it is, then the
/// part from the first `{` to the last `}`. Whatever is found is still checked entry by entry.
fn parse_answer(raw: &[u8]) -> Result<Answer, ProposalError> {
    if let Ok(answer) = serde_json::from_slice::<Answer>(raw) {
        return Ok(answer);
    }
    let first = raw.iter().position(|&b| b == b'{');
    let last = raw.iter().rposition(|&b| b == b'}');
    if let (Some(first), Some(last)) = (first, last) {
        if first < last {
            if let Ok(answer) = serde_json::from_slice::<Answer>(&raw[first..=last]) {
                return Ok(answer);
            }
        }
    }
    Err(ProposalError::BadOutput(
        "the model's answer is not JSON of the form {\"tags\": [{\"tag\": ..., \"quote\": ...}]}"
            .to_string(),
    ))
}

/// A tag id that is safe to put in a message: only a well-formed id is echoed.
pub(crate) fn echo(tag: &str) -> String {
    if is_snake_case(tag) && tag.len() <= 64 {
        format!("`{tag}`")
    } else {
        "an unreadable tag".to_string()
    }
}

/// Turn a model's answer into proposals for one document.
pub fn import(input: &ImportInput<'_>, defs: &Definitions) -> Result<ProposalFile, ProposalError> {
    let model = clean_label("the model name", input.model)?;
    let model_version = clean_label("the model version", input.model_version)?;
    check_date(input.run_date)?;
    if !is_sha256_hex(input.prompt_sha256) {
        return Err(ProposalError::BadRun(
            "the prompt hash must be 64 lowercase hex characters".to_string(),
        ));
    }

    let answer = parse_answer(input.model_output)?;
    if answer.tags.len() > MAX_ENTRIES {
        return Err(ProposalError::BadOutput(format!(
            "the answer has {} entries; more than {MAX_ENTRIES} is not a list of clauses",
            answer.tags.len()
        )));
    }

    let mut proposals = Vec::new();
    let mut rejected = Vec::new();
    for entry in answer.tags {
        let Some(tag) = entry.tag.filter(|tag| !tag.is_empty()) else {
            rejected.push("an entry has no tag".to_string());
            continue;
        };
        if !defs.has(&tag) {
            rejected.push(format!("{} is not a clause tag", echo(&tag)));
            continue;
        }
        let Some(quote) = entry.quote else {
            rejected.push(format!("an entry for `{tag}` has no quote"));
            continue;
        };
        match input.document.locate(&quote) {
            Ok((start, end)) => proposals.push(Proposal {
                start,
                end,
                tag,
                quote,
            }),
            Err(why) => rejected.push(format!("an entry for `{tag}`: {why}")),
        }
    }
    proposals.sort();
    proposals.dedup();

    let run = Run {
        model,
        model_version,
        hosting: input.hosting,
        prompt_sha256: input.prompt_sha256.to_string(),
        definitions_sha256: defs.sha256.clone(),
        run_date: input.run_date.to_string(),
    };
    let run_id = derive_run_id(
        &input.doc_id,
        input.document.sha256(),
        &run,
        input.model_output,
    );
    Ok(ProposalFile {
        format: FORMAT.to_string(),
        format_version: FORMAT_VERSION,
        run_id,
        doc_id: input.doc_id.to_string(),
        language: input.language,
        text_sha256: input.document.sha256().to_string(),
        run,
        proposals,
        rejected_at_import: rejected,
    })
}

/// The id of a run: a hash of everything that went into it, shortened to 16 hex characters. The same
/// answer on the same text under the same settings gives the same id, so importing twice is noticed.
fn derive_run_id(doc: &DocId, text_sha256: &str, run: &Run, output: &[u8]) -> String {
    let mut buffer = Vec::new();
    for part in [
        "nancy-clause-run-v1",
        doc.as_str(),
        text_sha256,
        &run.model,
        &run.model_version,
        run.hosting.as_str(),
        &run.prompt_sha256,
        &run.definitions_sha256,
        &run.run_date,
    ] {
        buffer.extend_from_slice(part.as_bytes());
        buffer.push(0);
    }
    buffer.extend_from_slice(sha256_hex(output).as_bytes());
    sha256_hex(&buffer)[..16].to_string()
}

fn is_run_id(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

impl ProposalFile {
    /// The file's content: pretty JSON ending in a newline.
    pub fn to_json(&self) -> String {
        let mut json = serde_json::to_string_pretty(self).unwrap_or_default();
        json.push('\n');
        json
    }

    /// The document this is about.
    pub fn doc(&self) -> Result<DocId, ProposalError> {
        DocId::new(&self.doc_id).map_err(|err| ProposalError::BadFile(err.to_string()))
    }

    /// Check everything that can be checked without the text.
    pub fn check(&self, defs: &Definitions) -> Result<(), ProposalError> {
        let bad = |why: String| Err(ProposalError::BadFile(why));
        if self.format != FORMAT || self.format_version != FORMAT_VERSION {
            return bad(format!("not a {FORMAT} file of version {FORMAT_VERSION}"));
        }
        if !is_run_id(&self.run_id) {
            return bad("run_id is not 16 hex characters".to_string());
        }
        self.doc()?;
        if !is_sha256_hex(&self.text_sha256)
            || !is_sha256_hex(&self.run.prompt_sha256)
            || !is_sha256_hex(&self.run.definitions_sha256)
        {
            return bad("a hash is not 64 lowercase hex characters".to_string());
        }
        clean_label("the model name", &self.run.model)?;
        clean_label("the model version", &self.run.model_version)?;
        check_date(&self.run.run_date)?;
        let mut previous: Option<&Proposal> = None;
        for proposal in &self.proposals {
            if !defs.has(&proposal.tag) {
                return bad(format!("{} is not a clause tag", echo(&proposal.tag)));
            }
            if proposal.start >= proposal.end
                || proposal.quote.chars().count() != proposal.end - proposal.start
            {
                return bad(format!(
                    "a proposal for `{}` has offsets that do not fit its quote",
                    proposal.tag
                ));
            }
            if previous.is_some_and(|before| before >= proposal) {
                return bad("proposals are not sorted and unique".to_string());
            }
            previous = Some(proposal);
        }
        Ok(())
    }
}

/// Read every `*.json` file in a folder, check each, and refuse a file whose name is not its run id
/// (which also means no run id can appear twice). Files are returned sorted by run id.
pub fn load_dir(dir: &Path, defs: &Definitions) -> Result<Vec<ProposalFile>, Vec<String>> {
    let entries = std::fs::read_dir(dir)
        .map_err(|err| vec![format!("cannot read {}: {err}", dir.display())])?;
    let mut paths: Vec<_> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json") && path.is_file())
        .collect();
    paths.sort();

    let mut files = Vec::new();
    let mut issues = Vec::new();
    for path in paths {
        let name = path
            .file_name()
            .map_or(String::new(), |n| n.to_string_lossy().into_owned());
        let raw = match crate::receipt::read_limited(&path, MAX_OUTPUT_BYTES * 4) {
            Ok(raw) => raw,
            Err(err) => {
                issues.push(format!("{name}: {err}"));
                continue;
            }
        };
        let file: ProposalFile = match serde_json::from_slice(&raw) {
            Ok(file) => file,
            Err(err) => {
                issues.push(format!("{name}: not a proposals file ({err})"));
                continue;
            }
        };
        if let Err(err) = file.check(defs) {
            issues.push(format!("{name}: {err}"));
            continue;
        }
        if path
            .file_stem()
            .is_none_or(|stem| stem.to_string_lossy() != file.run_id)
        {
            issues.push(format!(
                "{name}: the file name is not its run_id {}",
                file.run_id
            ));
            continue;
        }
        files.push(file);
    }
    files.sort_by(|a, b| a.run_id.cmp(&b.run_id));
    if issues.is_empty() {
        Ok(files)
    } else {
        Err(issues)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PROMPT: &str = "1111111111111111111111111111111111111111111111111111111111111111";

    fn defs() -> Definitions {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/v0");
        Definitions::load(&root).unwrap()
    }

    fn doc(text: &str) -> Document {
        Document::from_bytes(text.as_bytes().to_vec()).unwrap()
    }

    fn run(document: &Document, output: &str) -> ProposalFile {
        let input = ImportInput {
            doc_id: DocId::new("Example/Privacy Policy").unwrap(),
            language: Language::En,
            document,
            model_output: output.as_bytes(),
            model: "test-model",
            model_version: "1.0",
            hosting: Hosting::Local,
            run_date: "2026-12-03",
            prompt_sha256: PROMPT,
        };
        import(&input, &defs()).unwrap()
    }

    const TEXT: &str = "We never sell your data. You can ask us to delete your account. We never sell your data to anyone else.";

    #[test]
    fn a_good_answer_becomes_proposals_with_offsets_nancy_computed() {
        let d = doc(TEXT);
        let file = run(
            &d,
            r#"{"tags":[{"tag":"deletion_rights","quote":"You can ask us to delete your account."}]}"#,
        );
        assert_eq!(file.proposals.len(), 1);
        let p = &file.proposals[0];
        assert_eq!((p.start, p.end), (25, 63));
        assert_eq!(d.slice(p.start, p.end), Some(p.quote.as_str()));
        assert!(file.rejected_at_import.is_empty());
        assert!(file.check(&defs()).is_ok());
    }

    #[test]
    fn what_cannot_be_kept_is_counted_with_its_reason() {
        let d = doc(TEXT);
        let file = run(
            &d,
            r#"{"tags":[
                {"tag":"deletion_rights","quote":"You can ask us to delete your account."},
                {"tag":"deletion_rights","quote":"You may erase everything."},
                {"tag":"sale_or_sharing","quote":"We never sell your data"},
                {"tag":"made_up","quote":"We never sell your data to anyone else."},
                {"tag":"model_training"},
                {"quote":"We never sell your data."},
                {"tag":"sale_or_sharing","quote":"We never sell your data to anyone else."}
            ]}"#,
        );
        let kept: Vec<&str> = file.proposals.iter().map(|p| p.tag.as_str()).collect();
        assert_eq!(kept, ["deletion_rights", "sale_or_sharing"]);
        let reasons = file.rejected_at_import.join("\n");
        for expected in [
            "not in the text, character for character",
            "occurs more than once",
            "`made_up` is not a clause tag",
            "`model_training` has no quote",
            "an entry has no tag",
        ] {
            assert!(reasons.contains(expected), "no `{expected}` in:\n{reasons}");
        }
        assert_eq!(file.rejected_at_import.len(), 5);
    }

    #[test]
    fn json_inside_a_code_fence_or_a_sentence_is_found() {
        let d = doc(TEXT);
        let fenced = "Here you go:\n```json\n{\"tags\":[{\"tag\":\"deletion_rights\",\"quote\":\"You can ask us to delete your account.\"}]}\n```";
        assert_eq!(run(&d, fenced).proposals.len(), 1);
    }

    #[test]
    fn an_answer_that_is_not_the_expected_json_is_refused_as_a_whole() {
        let d = doc(TEXT);
        let input = |output: &'static str| ImportInput {
            doc_id: DocId::new("x").unwrap(),
            language: Language::En,
            document: &d,
            model_output: output.as_bytes(),
            model: "m",
            model_version: "1",
            hosting: Hosting::Local,
            run_date: "2026-12-03",
            prompt_sha256: PROMPT,
        };
        for output in ["I found nothing.", "{\"tags\": 5}", "[]", ""] {
            assert!(
                matches!(
                    import(&input(output), &defs()),
                    Err(ProposalError::BadOutput(_))
                ),
                "{output}"
            );
        }
    }

    #[test]
    fn an_empty_list_is_a_valid_answer() {
        let file = run(&doc(TEXT), r#"{"tags": []}"#);
        assert!(file.proposals.is_empty() && file.rejected_at_import.is_empty());
    }

    #[test]
    fn the_run_id_follows_the_inputs() {
        let d = doc(TEXT);
        let answer = r#"{"tags":[]}"#;
        let a = run(&d, answer);
        assert_eq!(a.run_id, run(&d, answer).run_id);
        assert_ne!(
            a.run_id,
            run(&d, r#"{"tags": []}"#).run_id,
            "the answer's bytes count"
        );
        assert_ne!(a.run_id, run(&doc("other text"), answer).run_id);
    }

    #[test]
    fn a_bad_model_name_or_date_or_prompt_hash_is_refused() {
        let d = doc(TEXT);
        let make = |model: &'static str, date: &'static str, prompt: &'static str| {
            let input = ImportInput {
                doc_id: DocId::new("x").unwrap(),
                language: Language::En,
                document: &d,
                model_output: br#"{"tags":[]}"#,
                model,
                model_version: "1",
                hosting: Hosting::Local,
                run_date: date,
                prompt_sha256: prompt,
            };
            import(&input, &defs())
        };
        assert!(make("", "2026-12-03", PROMPT).is_err());
        assert!(make("bad\nname", "2026-12-03", PROMPT).is_err());
        assert!(make("m", "03/12/2026", PROMPT).is_err());
        assert!(make("m", "2026-13-01", PROMPT).is_err());
        assert!(make("m", "2026-12-03", "abc").is_err());
        assert!(make("m", "2026-12-03", PROMPT).is_ok());
    }

    #[test]
    fn a_file_whose_offsets_do_not_fit_its_quote_fails_the_check() {
        let d = doc(TEXT);
        let mut file = run(
            &d,
            r#"{"tags":[{"tag":"deletion_rights","quote":"You can ask us to delete your account."}]}"#,
        );
        file.proposals[0].end += 1;
        assert!(file.check(&defs()).is_err());
    }

    #[test]
    fn load_dir_refuses_a_renamed_file_and_a_repeated_run() {
        let d = doc(TEXT);
        let file = run(&d, r#"{"tags":[]}"#);
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(format!("{}.json", file.run_id)),
            file.to_json(),
        )
        .unwrap();
        assert_eq!(load_dir(dir.path(), &defs()).unwrap().len(), 1);
        std::fs::write(dir.path().join("copy.json"), file.to_json()).unwrap();
        let issues = load_dir(dir.path(), &defs()).unwrap_err();
        assert!(
            issues[0].contains("the file name is not its run_id"),
            "{issues:?}"
        );
    }
}
