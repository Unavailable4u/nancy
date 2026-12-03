// SPDX-License-Identifier: AGPL-3.0-or-later
//! The review file (Patch 16, steps 2 and 4): a person classifies each change and writes what it
//! says, in English and Spanish. The CSV works as in Patch 15.

use std::collections::{BTreeMap, BTreeSet};

use crate::tagging::csvio;
use crate::tagging::definitions::Definitions;

use super::draft::{Draft, DraftChange};
use super::entry::is_person_role;
use super::{is_https_url, Bi, ChangeClass};

pub const HEADER: [&str; 15] = [
    "change_id",
    "doc_id",
    "from_commit",
    "to_commit",
    "tag",
    "found",
    "before",
    "after",
    "decision",
    "class",
    "summary_en",
    "summary_es",
    "case_slug",
    "case_source_url",
    "reviewer_role",
];
/// The first columns say what was found and are not to be edited.
const FIXED: usize = 8;

pub const MAX_SUMMARY_CHARS: usize = 400;

/// Beginnings of words that attribute intent, give a reason or judge. Matched at the start of a
/// word, in lower case.
const LOADED_EN: [&str; 22] = [
    "quietly",
    "secret",
    "sneak",
    "stealth",
    "hidden",
    "hides",
    "hid ",
    "because",
    "in order to",
    "to avoid",
    "intend",
    "deliberat",
    "mislead",
    "decepti",
    "deceiv",
    "admit",
    "caught",
    "illegal",
    "unlawful",
    "violat",
    "shady",
    "after pressure",
];
const LOADED_ES: [&str; 20] = [
    "silenciosa",
    "sigilos",
    "secret",
    "a escondidas",
    "oculta",
    "ocultó",
    "porque",
    "para evitar",
    "con el fin de",
    "intencional",
    "deliberad",
    "engañ",
    "admit",
    "admiti",
    "sorprendid",
    "ilegal",
    "ilícit",
    "viola",
    "vulneró",
    "tras la presión",
];

fn loaded_word(text: &str, list: &[&str]) -> Option<String> {
    let spaced: String = text
        .to_lowercase()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect();
    let padded = format!(
        " {} ",
        spaced.split_whitespace().collect::<Vec<_>>().join(" ")
    );
    list.iter()
        .find(|word| padded.contains(&format!(" {word}")))
        .map(|word| word.trim().to_string())
}

/// A summary is one short line in each language with no word from the list. This does not show
/// that it is neutral; it catches the obvious ways of saying why.
pub fn check_summaries(summary: &Bi) -> Result<(), String> {
    for (language, text, list) in [
        ("summary_en", &summary.en, &LOADED_EN[..]),
        ("summary_es", &summary.es, &LOADED_ES[..]),
    ] {
        if text.trim().is_empty() {
            return Err(format!("{language} is empty"));
        }
        if text.chars().count() > MAX_SUMMARY_CHARS || text.chars().any(char::is_control) {
            return Err(format!(
                "{language} must be one line of at most {MAX_SUMMARY_CHARS} characters"
            ));
        }
        if let Some(word) = loaded_word(text, list) {
            return Err(format!(
                "{language} uses \"{word}\": say what changed, not why, and do not judge it"
            ));
        }
    }
    Ok(())
}

fn fixed_cells(draft: &Draft, change: &DraftChange) -> [String; FIXED] {
    [
        change.id.clone(),
        draft.doc_id.clone(),
        draft.from.commit.clone(),
        draft.to.commit.clone(),
        change.tag.clone(),
        change.found().to_string(),
        change.before.clone().unwrap_or_default(),
        change.after.clone().unwrap_or_default(),
    ]
}

/// One row per change, with the reviewer's columns blank.
pub fn export(changes: &BTreeMap<String, (Draft, usize)>) -> String {
    let mut rows: Vec<(&Draft, usize)> = changes.values().map(|(d, at)| (d, *at)).collect();
    rows.sort_by(|a, b| (&a.0.doc_id, &a.0.to.date, a.1).cmp(&(&b.0.doc_id, &b.0.to.date, b.1)));
    let mut out = String::new();
    csvio::write_row(&mut out, &HEADER);
    for (draft, at) in rows {
        let fixed = fixed_cells(draft, &draft.changes[at]);
        let mut cells: Vec<&str> = fixed.iter().map(String::as_str).collect();
        cells.resize(HEADER.len(), "");
        csvio::write_row(&mut out, &cells);
    }
    out
}

/// A row a person decided to publish.
#[derive(Debug, Clone)]
pub struct Approved {
    pub line: usize,
    pub draft: Draft,
    pub change: DraftChange,
    pub class: ChangeClass,
    pub summary: Bi,
    /// Case slug and the source that documents the connection.
    pub case: Option<(String, String)>,
    pub reviewer_role: String,
}

#[derive(Debug, Default)]
pub struct Assessment {
    pub approved: Vec<Approved>,
    pub rejected: usize,
    pub undecided: usize,
    pub problems: Vec<String>,
}

pub fn assess(
    text: &str,
    changes: &BTreeMap<String, (Draft, usize)>,
    defs: &Definitions,
) -> Assessment {
    let mut out = Assessment::default();
    let rows = match csvio::parse(text) {
        Ok(rows) => rows,
        Err(err) => {
            out.problems.push(err.to_string());
            return out;
        }
    };
    if rows
        .first()
        .is_none_or(|head| head.cells.iter().map(|c| c.trim()).ne(HEADER))
    {
        out.problems
            .push(format!("the first line must be: {}", HEADER.join(",")));
        return out;
    }
    let mut seen = BTreeSet::new();
    for row in &rows[1..] {
        let line = row.line;
        let mut problem = |why: String| out.problems.push(format!("line {line}: {why}"));
        if row.cells.len() != HEADER.len() {
            problem(format!("expected {} cells", HEADER.len()));
            continue;
        }
        let cell = |at: usize| row.cells[at].trim();
        let Some((draft, at)) = changes.get(cell(0)) else {
            problem("this change is not in the drafts folder".to_string());
            continue;
        };
        let change = &draft.changes[*at];
        // Spreadsheets may rewrite line endings inside a cell.
        let same = fixed_cells(draft, change)
            .iter()
            .zip(&row.cells)
            .all(|(a, b)| a.replace("\r\n", "\n") == b.replace("\r\n", "\n"));
        if !same {
            problem(format!(
                "the columns {} to {} are not to be edited",
                HEADER[0],
                HEADER[FIXED - 1]
            ));
            continue;
        }
        if !seen.insert(change.id.clone()) {
            problem("this change is on two rows".to_string());
            continue;
        }
        match cell(8).to_lowercase().as_str() {
            "" => {
                out.undecided += 1;
                continue;
            }
            "reject" | "rechazar" => {
                if is_person_role(cell(14)) {
                    out.rejected += 1;
                } else {
                    problem("a decision needs a person's reviewer_role".to_string());
                }
                continue;
            }
            "publish" | "publicar" => {}
            _ => {
                problem("decision must be publish or reject (or blank)".to_string());
                continue;
            }
        }
        if !defs.has(&change.tag) {
            problem("the tag is not in the definitions".to_string());
            continue;
        }
        let Some(class) = ChangeClass::parse(cell(9))
            .filter(|c| c.fits(change.before.is_some(), change.after.is_some()))
        else {
            problem(format!(
                "class must be one that fits a passage that was {}: added, removed, softened, strengthened or reworded_only",
                change.found()
            ));
            continue;
        };
        let summary = Bi {
            en: cell(10).to_string(),
            es: cell(11).to_string(),
        };
        if let Err(why) = check_summaries(&summary) {
            problem(why);
            continue;
        }
        let case = match (cell(12), cell(13)) {
            ("", "") => None,
            (slug, url) if !slug.is_empty() && is_https_url(url) => {
                Some((slug.to_string(), url.to_string()))
            }
            _ => {
                problem(
                    "a related case needs both case_slug and an https case_source_url that documents the connection"
                        .to_string(),
                );
                continue;
            }
        };
        if !is_person_role(cell(14)) {
            problem("reviewer_role must be recipient, custodian, lawyer or maintainer".to_string());
            continue;
        }
        out.approved.push(Approved {
            line,
            draft: draft.clone(),
            change: change.clone(),
            class,
            summary,
            case,
            reviewer_role: cell(14).to_string(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(en: &str, es: &str) -> Result<(), String> {
        check_summaries(&Bi {
            en: en.to_string(),
            es: es.to_string(),
        })
    }

    #[test]
    fn a_plain_statement_of_what_changed_passes() {
        assert!(check(
            "The sentence on sale now lists an exception for partners.",
            "La frase sobre venta ahora incluye una excepción para socios."
        )
        .is_ok());
    }

    #[test]
    fn saying_why_or_judging_is_refused_in_both_languages() {
        for (en, es) in [
            ("The company quietly removed it.", "Se eliminó la frase."),
            ("Removed to avoid scrutiny.", "Se eliminó la frase."),
            (
                "The sentence was removed.",
                "Se eliminó porque hubo preguntas.",
            ),
            ("The sentence was removed.", "La empresa engañó a usuarios."),
            ("The sentence was removed.", ""),
        ] {
            assert!(check(en, es).is_err(), "{en} / {es}");
        }
    }

    #[test]
    fn a_listed_word_inside_another_word_is_not_matched() {
        // "violat" must start a word.
        assert!(check("It names ultraviolet sensors.", "Nombra sensores.").is_ok());
    }
}
