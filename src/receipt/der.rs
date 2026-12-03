// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small corner of DER (ASN.1 binary encoding) that RFC 3161 needs (Patch 14).
//!
//! A reader that walks type-length-value elements, and a writer that builds them. It is not an
//! ASN.1 library: it understands the tags in this file, definite lengths up to four bytes and
//! nothing else. In particular it does not understand BER's indefinite length (`0x80`), which a
//! few time-stamp authorities use inside the CMS wrapper; such a response is refused with a
//! clear error and can still be checked with `openssl ts -verify`.
//!
//! The reader never checks a signature or a certificate. It only finds the parts of a response
//! that say which hash was stamped and when (see [`super::tsa`]).

use std::fmt;

pub const BOOLEAN: u8 = 0x01;
pub const INTEGER: u8 = 0x02;
pub const OCTET_STRING: u8 = 0x04;
pub const NULL: u8 = 0x05;
pub const OBJECT_IDENTIFIER: u8 = 0x06;
pub const UTF8_STRING: u8 = 0x0c;
pub const GENERALIZED_TIME: u8 = 0x18;
pub const SEQUENCE: u8 = 0x30;
pub const SET: u8 = 0x31;
/// `[0]`, constructed: the explicit wrapper CMS puts around the signed data and the content.
pub const CONTEXT_0: u8 = 0xa0;

/// Why bytes are not the DER this reader understands. Never carries the bytes themselves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DerError {
    /// The data ends before an element does.
    Truncated,
    /// BER indefinite length (`0x80`): not DER, and not supported here.
    IndefiniteLength,
    /// A length that needs more than four bytes, or the reserved `0xff`.
    BadLength,
    /// A tag number of 31 or more (a multi-byte tag), which RFC 3161 does not use.
    HighTagNumber,
    /// An element with another tag than the structure calls for.
    UnexpectedTag,
    /// Bytes left over after the last element of a structure.
    Trailing,
    /// An integer that is empty, negative or too large for where it is used.
    BadInteger,
}

impl fmt::Display for DerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            DerError::Truncated => "the data ends in the middle of an element",
            DerError::IndefiniteLength => {
                "uses BER indefinite lengths, which Nancy does not read (check it with openssl)"
            }
            DerError::BadLength => "has a length that is not valid DER",
            DerError::HighTagNumber => "has a multi-byte tag, which this kind of file does not use",
            DerError::UnexpectedTag => "is not shaped as expected",
            DerError::Trailing => "has bytes after the end of its structure",
            DerError::BadInteger => "has an integer that is empty, negative or too large",
        })
    }
}

impl std::error::Error for DerError {}

/// Walks the elements of one level of a DER structure, front to back.
#[derive(Debug, Clone, Copy)]
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader { rest: bytes }
    }

    pub fn is_empty(&self) -> bool {
        self.rest.is_empty()
    }

    /// The next element, whatever it is: its tag and its content.
    pub fn read(&mut self) -> Result<(u8, &'a [u8]), DerError> {
        let (&tag, rest) = self.rest.split_first().ok_or(DerError::Truncated)?;
        if tag & 0x1f == 0x1f {
            return Err(DerError::HighTagNumber);
        }
        let (&first, rest) = rest.split_first().ok_or(DerError::Truncated)?;
        let (len, rest) = match first {
            0x00..=0x7f => (usize::from(first), rest),
            0x80 => return Err(DerError::IndefiniteLength),
            0xff => return Err(DerError::BadLength),
            _ => {
                let count = usize::from(first & 0x7f);
                if count > 4 {
                    return Err(DerError::BadLength);
                }
                if rest.len() < count {
                    return Err(DerError::Truncated);
                }
                let (size, rest) = rest.split_at(count);
                let len = size
                    .iter()
                    .fold(0usize, |acc, &byte| (acc << 8) | usize::from(byte));
                (len, rest)
            }
        };
        if rest.len() < len {
            return Err(DerError::Truncated);
        }
        let (content, tail) = rest.split_at(len);
        self.rest = tail;
        Ok((tag, content))
    }

    /// The next element, which must have `tag`.
    pub fn expect(&mut self, tag: u8) -> Result<&'a [u8], DerError> {
        let mut peek = *self;
        let (found, content) = peek.read()?;
        if found != tag {
            return Err(DerError::UnexpectedTag);
        }
        *self = peek;
        Ok(content)
    }

    /// The next element if it has `tag`, `None` if it has another tag or nothing is left.
    pub fn optional(&mut self, tag: u8) -> Result<Option<&'a [u8]>, DerError> {
        if self.rest.first() == Some(&tag) {
            self.expect(tag).map(Some)
        } else {
            Ok(None)
        }
    }

    /// Fail if anything is left.
    pub fn finish(self) -> Result<(), DerError> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(DerError::Trailing)
        }
    }
}

/// The value of a small non-negative INTEGER (up to four bytes), such as a status code.
pub fn small_uint(content: &[u8]) -> Result<u32, DerError> {
    match content.first() {
        Some(&first) if first < 0x80 && content.len() <= 4 => Ok(content
            .iter()
            .fold(0u32, |acc, &byte| (acc << 8) | u32::from(byte))),
        _ => Err(DerError::BadInteger),
    }
}

/// One element: `tag`, a minimal definite length, `content`.
pub fn encode(tag: u8, content: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(content.len() + 6);
    out.push(tag);
    let len = content.len();
    if len < 0x80 {
        out.push(len as u8);
    } else {
        let bytes = len.to_be_bytes();
        let skip = bytes.iter().take_while(|&&byte| byte == 0).count();
        let significant = &bytes[skip..];
        out.push(0x80 | significant.len() as u8);
        out.extend_from_slice(significant);
    }
    out.extend_from_slice(content);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_and_long_lengths_round_trip() {
        for len in [0usize, 1, 127, 128, 255, 256, 65_535, 65_536, 70_000] {
            let content = vec![0xab; len];
            let encoded = encode(OCTET_STRING, &content);
            let mut reader = Reader::new(&encoded);
            assert_eq!(reader.expect(OCTET_STRING).unwrap(), &content[..], "{len}");
            reader.finish().unwrap();
        }
    }

    #[test]
    fn lengths_are_minimal_when_written() {
        assert_eq!(encode(NULL, &[]), [0x05, 0x00]);
        assert_eq!(&encode(OCTET_STRING, &[0; 127])[..2], [0x04, 0x7f]);
        assert_eq!(&encode(OCTET_STRING, &[0; 128])[..3], [0x04, 0x81, 0x80]);
        assert_eq!(
            &encode(OCTET_STRING, &[0; 256])[..4],
            [0x04, 0x82, 0x01, 0x00]
        );
    }

    #[test]
    fn a_truncated_element_is_refused() {
        assert_eq!(Reader::new(&[]).read(), Err(DerError::Truncated));
        assert_eq!(Reader::new(&[0x04]).read(), Err(DerError::Truncated));
        assert_eq!(
            Reader::new(&[0x04, 0x05, 1, 2]).read(),
            Err(DerError::Truncated)
        );
        assert_eq!(
            Reader::new(&[0x04, 0x82, 0x01]).read(),
            Err(DerError::Truncated)
        );
    }

    #[test]
    fn indefinite_and_oversized_lengths_are_refused() {
        assert_eq!(
            Reader::new(&[0x30, 0x80, 0x00, 0x00]).read(),
            Err(DerError::IndefiniteLength)
        );
        assert_eq!(
            Reader::new(&[0x30, 0x85, 1, 0, 0, 0, 0]).read(),
            Err(DerError::BadLength)
        );
        assert_eq!(Reader::new(&[0x30, 0xff]).read(), Err(DerError::BadLength));
    }

    #[test]
    fn a_huge_declared_length_does_not_allocate_or_overflow() {
        // Four length bytes claiming 4 GiB, with three bytes of data behind them.
        let bytes = [0x04, 0x84, 0xff, 0xff, 0xff, 0xff, 1, 2, 3];
        assert_eq!(Reader::new(&bytes).read(), Err(DerError::Truncated));
    }

    #[test]
    fn multi_byte_tags_are_refused() {
        assert_eq!(
            Reader::new(&[0x1f, 0x01, 0x00]).read(),
            Err(DerError::HighTagNumber)
        );
    }

    #[test]
    fn expect_does_not_consume_on_a_wrong_tag() {
        let bytes = encode(INTEGER, &[1]);
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.expect(OCTET_STRING), Err(DerError::UnexpectedTag));
        assert_eq!(reader.expect(INTEGER).unwrap(), [1]);
    }

    #[test]
    fn optional_skips_nothing_when_the_tag_differs() {
        let bytes = encode(INTEGER, &[7]);
        let mut reader = Reader::new(&bytes);
        assert_eq!(reader.optional(SEQUENCE).unwrap(), None);
        assert_eq!(reader.optional(INTEGER).unwrap(), Some(&[7u8][..]));
        assert_eq!(reader.optional(INTEGER).unwrap(), None);
    }

    #[test]
    fn finish_reports_trailing_bytes() {
        let mut bytes = encode(NULL, &[]);
        bytes.push(0);
        let mut reader = Reader::new(&bytes);
        reader.expect(NULL).unwrap();
        assert_eq!(reader.finish(), Err(DerError::Trailing));
    }

    #[test]
    fn small_uint_accepts_only_small_non_negative_integers() {
        assert_eq!(small_uint(&[0]), Ok(0));
        assert_eq!(small_uint(&[0x02]), Ok(2));
        assert_eq!(small_uint(&[0x01, 0x00]), Ok(256));
        assert_eq!(small_uint(&[]), Err(DerError::BadInteger));
        assert_eq!(small_uint(&[0x80]), Err(DerError::BadInteger));
        assert_eq!(small_uint(&[1, 0, 0, 0, 0]), Err(DerError::BadInteger));
    }
}
