// SPDX-License-Identifier: AGPL-3.0-or-later
//! A policy text as the tagging pipeline sees it: bytes that hash to a version, and character
//! offsets that name a passage.
//!
//! **Offsets** count Unicode scalar values (what Python calls characters), from 0, and are
//! half-open: `[start, end)`. Bytes would break on any accented letter, and Spanish policies are in
//! scope. The text is used exactly as stored: no normalisation, so a changed byte changes the hash.
//!
//! **The hash is the version.** Every review is tied to the SHA-256 of the exact bytes that were
//! read (ADR-0011). When a policy changes, its hash changes and every earlier review stops applying:
//! that is the re-review rule of Patch 15, step 6, and it needs no list of what changed.

use std::fmt;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::ledger::Hex32;

/// The largest policy text read. Policies are tens of kilobytes; a megabyte is already unusual.
pub const MAX_TEXT_BYTES: usize = 2 * 1024 * 1024;

/// The longest quote accepted, in characters. A quote is a passage, not a document.
pub const MAX_QUOTE_CHARS: usize = 2_000;

/// SHA-256 of `bytes`, as 64 lowercase hex characters.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Hex32::from_bytes(Sha256::digest(bytes).into()).to_string()
}

/// Is this 64 lowercase hex characters?
pub fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

// ---------------------------------------------------------------------------------------------
// Document ids
// ---------------------------------------------------------------------------------------------

/// What a document is called: a relative path without the `.md`, such as
/// `Example Product/Privacy Policy`, which is where an Open Terms Archive versions repository keeps
/// the text. Only letters, digits, spaces and `. _ - / ( )` are allowed, so an id can be used as a
/// file path without escaping the folder it is joined to, and never starts a spreadsheet formula.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DocId(String);

/// Why a string is not a document id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BadDocId(pub &'static str);

impl fmt::Display for BadDocId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a document id: {}", self.0)
    }
}

impl std::error::Error for BadDocId {}

impl DocId {
    pub fn new(text: &str) -> Result<DocId, BadDocId> {
        if text.is_empty() || text.len() > 200 {
            return Err(BadDocId("it must be 1 to 200 bytes"));
        }
        if !text
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-' | '/' | '(' | ')'))
        {
            return Err(BadDocId("use only letters, digits, spaces and . _ - / ( )"));
        }
        if !text.chars().next().is_some_and(char::is_alphanumeric) {
            return Err(BadDocId("it must start with a letter or digit"));
        }
        if text.ends_with(' ') || text.ends_with('/') {
            return Err(BadDocId("it must not end with a space or a slash"));
        }
        for segment in text.split('/') {
            if segment.is_empty() || segment.starts_with('.') || segment.trim() != segment {
                return Err(BadDocId(
                    "each part between slashes must be non-empty, must not start with a dot and must not start or end with a space",
                ));
            }
        }
        Ok(DocId(text.to_string()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Where this document's text is, under a versions folder: `<dir>/<id>.md`.
    pub fn path_in(&self, versions: &Path) -> PathBuf {
        versions.join(format!("{}.md", self.0))
    }
}

impl fmt::Display for DocId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::str::FromStr for DocId {
    type Err = BadDocId;

    fn from_str(text: &str) -> Result<DocId, BadDocId> {
        DocId::new(text)
    }
}

// ---------------------------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------------------------

/// Why a text cannot be used.
#[derive(Debug)]
pub enum TextError {
    Io(std::io::Error),
    TooLarge,
    NotUtf8,
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextError::Io(err) => write!(f, "cannot read the text: {err}"),
            TextError::TooLarge => write!(
                f,
                "the text is larger than {MAX_TEXT_BYTES} bytes; a policy is much shorter than that"
            ),
            TextError::NotUtf8 => write!(f, "the text is not valid UTF-8"),
        }
    }
}

impl std::error::Error for TextError {}

/// Why a quote cannot be turned into offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocateError {
    /// Empty, or only white space.
    Empty,
    /// Longer than [`MAX_QUOTE_CHARS`].
    TooLong,
    /// Not in the text, character for character.
    NotFound,
    /// In the text more than once. The quote has to say which.
    Ambiguous,
}

impl fmt::Display for LocateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            LocateError::Empty => "the quote is empty",
            LocateError::TooLong => "the quote is longer than a passage can be",
            LocateError::NotFound => "the quote is not in the text, character for character",
            LocateError::Ambiguous => {
                "the quote occurs more than once in the text; a longer quote is needed"
            }
        })
    }
}

/// A text with its hash and an index from character offsets to byte positions.
#[derive(Debug, Clone)]
pub struct Document {
    text: String,
    sha256: String,
    /// Byte position of each character, then the length of the text, so `starts[n]` is where
    /// character `n` begins and `starts[chars]` is the end.
    starts: Vec<usize>,
}

impl Document {
    pub fn from_bytes(raw: Vec<u8>) -> Result<Document, TextError> {
        if raw.len() > MAX_TEXT_BYTES {
            return Err(TextError::TooLarge);
        }
        let sha256 = sha256_hex(&raw);
        let text = String::from_utf8(raw).map_err(|_| TextError::NotUtf8)?;
        let mut starts: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
        starts.push(text.len());
        Ok(Document {
            text,
            sha256,
            starts,
        })
    }

    pub fn read(path: &Path) -> Result<Document, TextError> {
        let raw = crate::receipt::read_limited(path, MAX_TEXT_BYTES).map_err(|err| {
            if err.kind() == std::io::ErrorKind::InvalidData {
                TextError::TooLarge
            } else {
                TextError::Io(err)
            }
        })?;
        Document::from_bytes(raw)
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn sha256(&self) -> &str {
        &self.sha256
    }

    /// Length in characters.
    pub fn chars(&self) -> usize {
        self.starts.len() - 1
    }

    /// The characters in `[start, end)`, or `None` if the range is empty or outside the text.
    pub fn slice(&self, start: usize, end: usize) -> Option<&str> {
        if start >= end || end > self.chars() {
            return None;
        }
        Some(&self.text[self.starts[start]..self.starts[end]])
    }

    /// The character offsets of `quote`, which must occur exactly once.
    pub fn locate(&self, quote: &str) -> Result<(usize, usize), LocateError> {
        if quote.trim().is_empty() {
            return Err(LocateError::Empty);
        }
        let quote_chars = quote.chars().count();
        if quote_chars > MAX_QUOTE_CHARS {
            return Err(LocateError::TooLong);
        }
        let mut found: Option<usize> = None;
        let mut from = 0;
        while let Some(at) = self.text[from..].find(quote) {
            let byte = from + at;
            if found.is_some() {
                return Err(LocateError::Ambiguous);
            }
            found = Some(byte);
            // Step one character, so a quote that overlaps itself is still seen twice.
            let step = self.text[byte..].chars().next().map_or(1, char::len_utf8);
            from = byte + step;
        }
        let byte = found.ok_or(LocateError::NotFound)?;
        let start = self
            .starts
            .binary_search(&byte)
            .map_err(|_| LocateError::NotFound)?;
        Ok((start, start + quote_chars))
    }
}

/// Read the text of `id` from a versions folder.
pub fn read_version(versions: &Path, id: &DocId) -> Result<Document, TextError> {
    Document::read(&id.path_in(versions))
}

/// A versions folder whose texts are read once each. A text that cannot be read is remembered as an
/// error message, so it is reported once and not once per row that mentions it.
pub struct Versions<'a> {
    dir: &'a Path,
    cache: std::collections::BTreeMap<String, Result<Document, String>>,
}

impl<'a> Versions<'a> {
    pub fn new(dir: &'a Path) -> Versions<'a> {
        Versions {
            dir,
            cache: std::collections::BTreeMap::new(),
        }
    }

    /// The current text of `id`, or why it cannot be had.
    pub fn get(&mut self, id: &DocId) -> Result<&Document, &str> {
        let dir = self.dir;
        self.cache
            .entry(id.to_string())
            .or_insert_with(|| {
                read_version(dir, id)
                    .map_err(|err| format!("{id}: {err} ({})", id.path_in(dir).display()))
            })
            .as_ref()
            .map_err(String::as_str)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> Document {
        Document::from_bytes(text.as_bytes().to_vec()).unwrap()
    }

    #[test]
    fn offsets_count_characters_not_bytes() {
        let d = doc("Política de privacidad. Compartimos datos con socios.");
        let (start, end) = d.locate("Compartimos datos con socios.").unwrap();
        assert_eq!(start, 24);
        assert_eq!(d.slice(start, end), Some("Compartimos datos con socios."));
        // Bytes would put this at 25, because "í" is two bytes.
        assert_ne!(d.text().find("Compartimos").unwrap(), start);
    }

    #[test]
    fn a_quote_must_occur_exactly_once() {
        let d = doc("We share data. We share data. We delete data.");
        assert_eq!(d.locate("We share data."), Err(LocateError::Ambiguous));
        assert_eq!(d.locate("We delete data."), Ok((30, 45)));
        assert_eq!(d.locate("We sell data."), Err(LocateError::NotFound));
        assert_eq!(d.locate("  "), Err(LocateError::Empty));
    }

    #[test]
    fn overlapping_repeats_are_ambiguous() {
        assert_eq!(doc("aaa").locate("aa"), Err(LocateError::Ambiguous));
    }

    #[test]
    fn a_quote_that_differs_by_one_character_is_not_found() {
        let d = doc("We never sell your data.");
        assert_eq!(d.locate("We never sell your data"), Ok((0, 23)));
        assert_eq!(
            d.locate("we never sell your data"),
            Err(LocateError::NotFound)
        );
        assert_eq!(
            d.locate("We never  sell your data"),
            Err(LocateError::NotFound)
        );
    }

    #[test]
    fn slice_refuses_empty_and_outside_ranges() {
        let d = doc("abc");
        assert_eq!(d.slice(0, 3), Some("abc"));
        assert_eq!(d.slice(1, 1), None);
        assert_eq!(d.slice(2, 1), None);
        assert_eq!(d.slice(0, 4), None);
    }

    #[test]
    fn a_text_that_is_not_utf8_is_refused() {
        assert!(matches!(
            Document::from_bytes(vec![0xff, 0xfe, b'a']),
            Err(TextError::NotUtf8)
        ));
    }

    #[test]
    fn any_change_to_the_text_changes_the_hash() {
        assert_ne!(
            doc("We never sell data.").sha256(),
            doc("We never sell data!").sha256()
        );
        assert_eq!(doc("same").sha256(), doc("same").sha256());
        assert!(is_sha256_hex(doc("x").sha256()));
    }

    #[test]
    fn document_ids_cannot_leave_their_folder_or_start_a_formula() {
        for good in [
            "Emotiv/Privacy Policy",
            "Muse (Interaxon)/Terms.of.Service",
            "a",
        ] {
            assert!(DocId::new(good).is_ok(), "{good}");
        }
        for bad in [
            "",
            "../secret",
            "a/../b",
            "/etc/passwd",
            "a//b",
            ".hidden/x",
            "a/.x",
            "=cmd",
            "+1",
            "@x",
            "-rf",
            "trailing/",
            "trailing ",
            "a/ b",
            "tab\there",
            "quote\"here",
            "back\\slash",
        ] {
            assert!(DocId::new(bad).is_err(), "{bad:?} should be refused");
        }
    }

    #[test]
    fn a_document_id_joins_under_the_versions_folder() {
        let id = DocId::new("Example/Privacy Policy").unwrap();
        assert_eq!(
            id.path_in(Path::new("/v")),
            Path::new("/v/Example/Privacy Policy.md")
        );
    }
}
