// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clause-level difference between two versions of a text (Patch 16, step 1).
//!
//! A text is cut into **segments**: lines, and sentences within a line. A tagged span is widened to
//! the whole segments it touches, so a tag on "we do not sell your data" still shows that the
//! sentence now ends "except to partners". A passage is **unchanged** when the same segments, in the
//! same order, are anywhere in the other text (spacing aside). Moving a clause is not a change.
//!
//! Passages that are left are paired, within one tag, by the share of words they have in common.
//! A pair is `changed`; the rest are `removed` or `added`. Nothing here judges meaning.
//!
//! Segments that changed without carrying a tag are listed too, for the reviewer only: they are
//! where a tag may have been missed.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// Two passages are paired when at least this share of their words is common (Dice coefficient).
pub const PAIR_THRESHOLD: f64 = 0.4;

/// A tagged span of one version, in character offsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub tag: String,
    pub start: usize,
    pub end: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Change {
    pub tag: String,
    /// The passage in the earlier version, exactly as stored.
    pub before: Option<String>,
    /// The passage in the later version.
    pub after: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Diff {
    pub changes: Vec<Change>,
    /// Segments only in the earlier text that no listed change covers.
    pub untagged_removed: Vec<String>,
    /// Segments only in the later text that no listed change covers.
    pub untagged_added: Vec<String>,
    /// Things a reviewer should know, such as unchanged text tagged on one side only.
    pub notes: Vec<String>,
}

struct Segment {
    bytes: Range<usize>,
    /// The words, joined by single spaces.
    norm: String,
}

fn push_segment(text: &str, from: usize, to: usize, out: &mut Vec<Segment>) {
    let piece = &text[from..to];
    let trimmed = piece.trim();
    if trimmed.is_empty() {
        return;
    }
    let start = from + (piece.len() - piece.trim_start().len());
    out.push(Segment {
        bytes: start..start + trimmed.len(),
        norm: trimmed.split_whitespace().collect::<Vec<_>>().join(" "),
    });
}

fn segments(text: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut from = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let end = at + c.len_utf8();
        let split = match c {
            '\n' => true,
            '.' | '!' | '?' => {
                let spaced = chars.peek().is_some_and(|(_, next)| next.is_whitespace());
                // "e.g. this" and the "1." of a numbered list do not end a sentence.
                let lower = text[end..]
                    .trim_start()
                    .chars()
                    .next()
                    .is_some_and(char::is_lowercase);
                let number = text[from..at].trim().chars().all(|d| d.is_ascii_digit());
                spaced && !lower && !number
            }
            _ => false,
        };
        if split {
            push_segment(text, from, end, &mut out);
            from = end;
        }
    }
    push_segment(text, from, text.len(), &mut out);
    out
}

/// The segments a character span touches.
fn touched(text: &str, segs: &[Segment], start: usize, end: usize) -> Option<Range<usize>> {
    let byte = |chars: usize| {
        text.char_indices()
            .map(|(at, _)| at)
            .chain([text.len()])
            .nth(chars)
    };
    let (from, to) = (byte(start)?, byte(end)?);
    let first = segs.iter().position(|s| s.bytes.end > from)?;
    let after = segs
        .iter()
        .position(|s| s.bytes.start >= to)
        .unwrap_or(segs.len());
    (first < after).then_some(first..after)
}

fn present(needle: &[Segment], hay: &[Segment]) -> bool {
    hay.windows(needle.len())
        .any(|window| window.iter().zip(needle).all(|(a, b)| a.norm == b.norm))
}

fn words(text: &str) -> Vec<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

fn similarity(a: &str, b: &str) -> f64 {
    let (a, b) = (words(a), words(b));
    if a.is_empty() || b.is_empty() {
        return 0.0;
    }
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for word in &a {
        *counts.entry(word).or_default() += 1;
    }
    let mut common = 0;
    for word in &b {
        if let Some(n) = counts.get_mut(word.as_str()).filter(|n| **n > 0) {
            *n -= 1;
            common += 1;
        }
    }
    (2 * common) as f64 / (a.len() + b.len()) as f64
}

/// One side: its text, segments and tagged passages as (tag, segment range).
struct Side<'a> {
    text: &'a str,
    segs: Vec<Segment>,
    tagged: BTreeSet<(String, usize, usize)>,
}

impl<'a> Side<'a> {
    fn new(text: &'a str, spans: &[Span]) -> Side<'a> {
        let segs = segments(text);
        let tagged = spans
            .iter()
            .filter_map(|span| {
                touched(text, &segs, span.start, span.end)
                    .map(|r| (span.tag.clone(), r.start, r.end))
            })
            .collect();
        Side { text, segs, tagged }
    }

    fn passage(&self, from: usize, to: usize) -> &'a str {
        &self.text[self.segs[from].bytes.start..self.segs[to - 1].bytes.end]
    }

    /// The tagged passages whose words are not in the other text, in text order.
    fn gone(&self, other: &Side<'_>) -> Vec<(String, usize, usize)> {
        let mut out: Vec<_> = self
            .tagged
            .iter()
            .filter(|(_, from, to)| !present(&self.segs[*from..*to], &other.segs))
            .cloned()
            .collect();
        out.sort_by(|a, b| (a.1, a.2, &a.0).cmp(&(b.1, b.2, &b.0)));
        out
    }

    /// Tags on passages that are in both texts but tagged that way on this side only.
    fn one_sided(&self, other: &Side<'_>) -> usize {
        self.tagged
            .iter()
            .filter(|(tag, from, to)| {
                present(&self.segs[*from..*to], &other.segs)
                    && !other.tagged.iter().any(|(t, f, e)| {
                        t == tag && {
                            let theirs = &other.segs[*f..*e];
                            let mine = &self.segs[*from..*to];
                            present(mine, theirs) || present(theirs, mine)
                        }
                    })
            })
            .count()
    }

    fn untagged(&self, other: &Side<'_>, covered: &BTreeSet<usize>) -> Vec<String> {
        let theirs: BTreeSet<&str> = other.segs.iter().map(|s| s.norm.as_str()).collect();
        self.segs
            .iter()
            .enumerate()
            .filter(|(at, s)| !covered.contains(at) && !theirs.contains(s.norm.as_str()))
            .map(|(_, s)| s.norm.clone())
            .collect()
    }
}

pub fn diff(before: &str, before_spans: &[Span], after: &str, after_spans: &[Span]) -> Diff {
    let old = Side::new(before, before_spans);
    let new = Side::new(after, after_spans);
    let (gone, came) = (old.gone(&new), new.gone(&old));

    let mut candidates = Vec::new();
    for (i, (tag, from, to)) in gone.iter().enumerate() {
        for (j, (other, f, t)) in came.iter().enumerate() {
            if tag == other {
                let score = similarity(old.passage(*from, *to), new.passage(*f, *t));
                if score >= PAIR_THRESHOLD {
                    candidates.push((score, i, j));
                }
            }
        }
    }
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    let mut pairs: BTreeMap<usize, usize> = BTreeMap::new();
    let mut taken = BTreeSet::new();
    for (_, i, j) in candidates {
        if !pairs.contains_key(&i) && !taken.contains(&j) {
            pairs.insert(i, j);
            taken.insert(j);
        }
    }

    let mut out = Diff::default();
    for (i, (tag, from, to)) in gone.iter().enumerate() {
        out.changes.push(Change {
            tag: tag.clone(),
            before: Some(old.passage(*from, *to).to_string()),
            after: pairs.get(&i).map(|&j| {
                let (_, f, t) = &came[j];
                new.passage(*f, *t).to_string()
            }),
        });
    }
    for (j, (tag, from, to)) in came.iter().enumerate() {
        if !taken.contains(&j) {
            out.changes.push(Change {
                tag: tag.clone(),
                before: None,
                after: Some(new.passage(*from, *to).to_string()),
            });
        }
    }

    let covered = |list: &[(String, usize, usize)]| -> BTreeSet<usize> {
        list.iter().flat_map(|(_, f, t)| *f..*t).collect()
    };
    out.untagged_removed = old.untagged(&new, &covered(&gone));
    out.untagged_added = new.untagged(&old, &covered(&came));
    for (count, which) in [
        (old.one_sided(&new), "earlier"),
        (new.one_sided(&old), "later"),
    ] {
        if count > 0 {
            out.notes.push(format!(
                "{count} passages are in both versions but tagged in the {which} one only; no change is listed for them, check the tagging"
            ));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str, tag: &str, quote: &str) -> Span {
        let at = text.find(quote).expect("quote in text");
        let start = text[..at].chars().count();
        Span {
            tag: tag.to_string(),
            start,
            end: start + quote.chars().count(),
        }
    }

    #[test]
    fn an_exception_added_to_a_sentence_is_seen_even_when_only_part_was_tagged() {
        let old = "We do not sell your data. You may leave.";
        let new = "We do not sell your data, except to partners. You may leave.";
        let out = diff(
            old,
            &[span(old, "sale", "We do not sell your data")],
            new,
            &[span(new, "sale", "We do not sell your data")],
        );
        assert_eq!(out.changes.len(), 1);
        assert_eq!(
            out.changes[0].before.as_deref(),
            Some("We do not sell your data.")
        );
        assert_eq!(
            out.changes[0].after.as_deref(),
            Some("We do not sell your data, except to partners.")
        );
        assert!(out.untagged_added.is_empty() && out.untagged_removed.is_empty());
    }

    #[test]
    fn moving_or_respacing_a_clause_is_not_a_change() {
        let old = "A first line.\nWe delete on request.";
        let new = "We  delete on request.\n\nA first line.";
        let out = diff(
            old,
            &[span(old, "deletion", "We delete on request.")],
            new,
            &[span(new, "deletion", "We  delete on request.")],
        );
        assert_eq!(out, Diff::default());
    }

    #[test]
    fn removed_and_added_passages_are_told_apart_and_not_paired_across_tags() {
        let old = "Data is anonymised before use. Hello.";
        let new = "We train models on your recordings. Hello.";
        let out = diff(
            old,
            &[span(old, "anon", "Data is anonymised before use.")],
            new,
            &[span(new, "training", "We train models on your recordings.")],
        );
        assert_eq!(out.changes.len(), 2);
        assert_eq!(
            (out.changes[0].tag.as_str(), &out.changes[0].after),
            ("anon", &None)
        );
        assert_eq!(
            (out.changes[1].tag.as_str(), &out.changes[1].before),
            ("training", &None)
        );
    }

    #[test]
    fn a_change_nobody_tagged_is_listed_for_the_reviewer() {
        let old = "Política de datos. Año uno.";
        let new = "Política de datos. Compartimos todo.";
        let out = diff(old, &[], new, &[]);
        assert!(out.changes.is_empty());
        assert_eq!(out.untagged_removed, ["Año uno."]);
        assert_eq!(out.untagged_added, ["Compartimos todo."]);
    }

    #[test]
    fn a_tag_on_one_side_of_unchanged_text_is_a_note_not_a_change() {
        let text = "We train models.";
        let out = diff(
            text,
            &[],
            text,
            &[span(text, "training", "We train models.")],
        );
        assert!(out.changes.is_empty());
        assert_eq!(out.notes.len(), 1);
    }

    #[test]
    fn abbreviations_and_list_numbers_do_not_split_a_sentence() {
        let found: Vec<String> = segments("1. We share, e.g. with labs. Next one.")
            .into_iter()
            .map(|s| s.norm)
            .collect();
        assert_eq!(found, ["1. We share, e.g. with labs.", "Next one."]);
    }
}
