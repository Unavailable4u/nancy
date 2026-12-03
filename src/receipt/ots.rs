// SPDX-License-Identifier: AGPL-3.0-or-later
//! OpenTimestamps proofs (`.ots` files) (Patch 14, ADR-0010).
//!
//! An OpenTimestamps proof says: starting from this file hash, apply these operations (append,
//! prepend, hash) and you reach a value that was committed to Bitcoin in this block, or that a
//! calendar server promised to commit (a *pending* attestation, replaced by a Bitcoin one some
//! hours later with `ots upgrade`).
//!
//! **What this module does.** It checks the file is a well-formed detached proof, reads the SHA-256
//! of the file it is for, and lists the attestations: Bitcoin block heights, pending calendar
//! addresses, and any kind it does not know.
//!
//! **What it does not do.** It does not run the operations and does not look at the Bitcoin
//! chain. That needs a Bitcoin node, which is the part of OpenTimestamps verification that cannot
//! be skipped: `ots verify -f FILE PROOF` with a local node (a pruned one is enough). A proof that
//! lists a Bitcoin attestation here has not been shown to lead to that block.
//!
//! The format, as read from the reference implementation's output and library:
//! ```text
//! magic (31 bytes) | version (varuint, 1) | file hash operation (0x08 = SHA-256) | digest (32)
//! then a timestamp tree:   timestamp := { 0xff tail } tail
//!                          tail      := 0x00 attestation | operation [data] timestamp
//! ```

use std::fmt;

use crate::ledger::Hex32;

/// `\x00OpenTimestamps\x00\x00Proof\x00\xbf\x89\xe2\xe8\x84\xe8\x92\x94`.
pub const MAGIC: [u8; 31] = [
    0x00, 0x4f, 0x70, 0x65, 0x6e, 0x54, 0x69, 0x6d, 0x65, 0x73, 0x74, 0x61, 0x6d, 0x70, 0x73, 0x00,
    0x00, 0x50, 0x72, 0x6f, 0x6f, 0x66, 0x00, 0xbf, 0x89, 0xe2, 0xe8, 0x84, 0xe8, 0x92, 0x94,
];

const VERSION: u64 = 1;
const OP_SHA256: u8 = 0x08;
/// Operations with no data: SHA-1, RIPEMD-160, SHA-256, Keccak-256, and the two old string ops.
const UNARY_OPS: [u8; 6] = [0x02, 0x03, 0x08, 0x67, 0xf2, 0xf3];
const OP_APPEND: u8 = 0xf0;
const OP_PREPEND: u8 = 0xf1;
const FORK: u8 = 0xff;
const ATTESTATION: u8 = 0x00;

const BITCOIN_TAG: [u8; 8] = [0x05, 0x88, 0x96, 0x0d, 0x73, 0xd7, 0x19, 0x01];
const PENDING_TAG: [u8; 8] = [0x83, 0xdf, 0xe3, 0x0d, 0x2e, 0xf9, 0x0c, 0x8e];

/// Limits from the reference library, so a hostile file cannot make the reader do unbounded work.
const MAX_DEPTH: usize = 256;
const MAX_OPERAND_LEN: u64 = 4096;
const MAX_ATTESTATION_LEN: u64 = 8192;
const MAX_URI_LEN: u64 = 1000;

/// What a well-formed proof says. Nothing here has been checked against Bitcoin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OtsInfo {
    /// The SHA-256 of the file the proof is for.
    pub digest: Hex32,
    /// Bitcoin block heights the proof claims to reach.
    pub bitcoin_heights: Vec<u64>,
    /// Calendar addresses that promised to commit the hash and have not (yet) been replaced by a
    /// Bitcoin attestation in this file.
    pub pending_calendars: Vec<String>,
    /// Attestations of a kind Nancy does not know (another chain, for example).
    pub other_attestations: usize,
}

impl OtsInfo {
    /// The proof lists at least one Bitcoin attestation. This is the state that no longer depends
    /// on a calendar server being there.
    pub fn is_complete(&self) -> bool {
        !self.bitcoin_heights.is_empty()
    }
}

/// Why a file is not a proof Nancy can read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OtsError {
    /// Does not start with the OpenTimestamps magic bytes.
    NotAProof,
    UnsupportedVersion,
    /// The proof is for a hash other than SHA-256.
    UnsupportedHash,
    Truncated,
    /// A number that does not fit, or an operand or attestation longer than the format allows.
    BadLength,
    /// An operation code that is not in the format.
    UnknownOperation,
    /// A calendar address with characters a calendar address does not have.
    BadCalendarAddress,
    /// A Bitcoin attestation whose payload is not just a block height.
    BadAttestation,
    /// Nested deeper than the reference library allows.
    TooDeep,
    /// Bytes after the end of the tree.
    Trailing,
    /// A well-formed tree with no attestation at all.
    NoAttestation,
}

impl fmt::Display for OtsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            OtsError::NotAProof => "this is not an OpenTimestamps proof (wrong file type)",
            OtsError::UnsupportedVersion => "this OpenTimestamps proof has an unknown version",
            OtsError::UnsupportedHash => "this OpenTimestamps proof is not for a SHA-256 value",
            OtsError::Truncated => "this OpenTimestamps proof ends in the middle of an element",
            OtsError::BadLength => "this OpenTimestamps proof has a length that is not valid",
            OtsError::UnknownOperation => "this OpenTimestamps proof uses an unknown operation",
            OtsError::BadCalendarAddress => {
                "this OpenTimestamps proof has a calendar address that is not valid"
            }
            OtsError::BadAttestation => "this OpenTimestamps proof has a malformed attestation",
            OtsError::TooDeep => "this OpenTimestamps proof is nested deeper than allowed",
            OtsError::Trailing => "this OpenTimestamps proof has bytes after its end",
            OtsError::NoAttestation => "this OpenTimestamps proof contains no attestation",
        })
    }
}

impl std::error::Error for OtsError {}

struct Walker<'a> {
    rest: &'a [u8],
    bitcoin_heights: Vec<u64>,
    pending_calendars: Vec<String>,
    other_attestations: usize,
}

impl<'a> Walker<'a> {
    fn byte(&mut self) -> Result<u8, OtsError> {
        let (&byte, rest) = self.rest.split_first().ok_or(OtsError::Truncated)?;
        self.rest = rest;
        Ok(byte)
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8], OtsError> {
        if self.rest.len() < count {
            return Err(OtsError::Truncated);
        }
        let (taken, rest) = self.rest.split_at(count);
        self.rest = rest;
        Ok(taken)
    }

    /// A little-endian base-128 number of up to 64 bits.
    fn varuint(&mut self) -> Result<u64, OtsError> {
        let mut value: u64 = 0;
        let mut shift = 0u32;
        loop {
            let byte = self.byte()?;
            let low = u64::from(byte & 0x7f);
            if shift >= 64 || (shift == 63 && low > 1) {
                return Err(OtsError::BadLength);
            }
            value |= low << shift;
            if byte & 0x80 == 0 {
                return Ok(value);
            }
            shift += 7;
        }
    }

    /// A length-prefixed byte string no longer than `max`.
    fn varbytes(&mut self, max: u64) -> Result<&'a [u8], OtsError> {
        let len = self.varuint()?;
        if len > max {
            return Err(OtsError::BadLength);
        }
        self.take(usize::try_from(len).map_err(|_| OtsError::BadLength)?)
    }

    fn timestamp(&mut self, depth: usize) -> Result<(), OtsError> {
        if depth > MAX_DEPTH {
            return Err(OtsError::TooDeep);
        }
        let mut tag = self.byte()?;
        while tag == FORK {
            let branch = self.byte()?;
            self.tail(branch, depth)?;
            tag = self.byte()?;
        }
        self.tail(tag, depth)
    }

    fn tail(&mut self, tag: u8, depth: usize) -> Result<(), OtsError> {
        if tag == ATTESTATION {
            return self.attestation();
        }
        if tag == OP_APPEND || tag == OP_PREPEND {
            self.varbytes(MAX_OPERAND_LEN)?;
        } else if !UNARY_OPS.contains(&tag) {
            return Err(OtsError::UnknownOperation);
        }
        self.timestamp(depth + 1)
    }

    fn attestation(&mut self) -> Result<(), OtsError> {
        let kind: [u8; 8] = self.take(8)?.try_into().map_err(|_| OtsError::Truncated)?;
        let payload = self.varbytes(MAX_ATTESTATION_LEN)?;
        let mut inner = Walker {
            rest: payload,
            bitcoin_heights: Vec::new(),
            pending_calendars: Vec::new(),
            other_attestations: 0,
        };
        if kind == BITCOIN_TAG {
            let height = inner.varuint().map_err(|_| OtsError::BadAttestation)?;
            if !inner.rest.is_empty() {
                return Err(OtsError::BadAttestation);
            }
            self.bitcoin_heights.push(height);
        } else if kind == PENDING_TAG {
            let uri = inner
                .varbytes(MAX_URI_LEN)
                .map_err(|_| OtsError::BadCalendarAddress)?;
            if !inner.rest.is_empty() || !uri.iter().copied().all(is_calendar_char) {
                return Err(OtsError::BadCalendarAddress);
            }
            // All bytes are ASCII (checked above), so this is valid UTF-8.
            self.pending_calendars
                .push(String::from_utf8_lossy(uri).into_owned());
        } else {
            self.other_attestations += 1;
        }
        Ok(())
    }
}

/// The characters the reference library allows in a calendar address.
fn is_calendar_char(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'/' | b':')
}

/// Read a detached `.ots` proof.
pub fn inspect_proof(bytes: &[u8]) -> Result<OtsInfo, OtsError> {
    let Some(rest) = bytes.strip_prefix(&MAGIC[..]) else {
        return Err(OtsError::NotAProof);
    };
    let mut walker = Walker {
        rest,
        bitcoin_heights: Vec::new(),
        pending_calendars: Vec::new(),
        other_attestations: 0,
    };
    if walker.varuint()? != VERSION {
        return Err(OtsError::UnsupportedVersion);
    }
    if walker.byte()? != OP_SHA256 {
        return Err(OtsError::UnsupportedHash);
    }
    let digest: [u8; 32] = walker
        .take(32)?
        .try_into()
        .map_err(|_| OtsError::Truncated)?;
    walker.timestamp(0)?;
    if !walker.rest.is_empty() {
        return Err(OtsError::Trailing);
    }
    if walker.bitcoin_heights.is_empty()
        && walker.pending_calendars.is_empty()
        && walker.other_attestations == 0
    {
        return Err(OtsError::NoAttestation);
    }
    let mut pending_calendars = walker.pending_calendars;
    // A calendar that has been upgraded to Bitcoin is still listed in a proof that kept both
    // branches. It is only pending if nothing in the file is complete.
    if !walker.bitcoin_heights.is_empty() {
        pending_calendars.clear();
    }
    Ok(OtsInfo {
        digest: Hex32::from_bytes(digest),
        bitcoin_heights: walker.bitcoin_heights,
        pending_calendars,
        other_attestations: walker.other_attestations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Real files, written by the reference library (python-opentimestamps 0.5.0) for the file
    // `nancy synthetic evidence file: not real data\n` and read back by its `ots info`. The
    // pending one lists a calendar, the Bitcoin one block 123456, the third both (a fork).
    const FILE_SHA256: &str = "94123a0c616ed331745495394a1afa057c6e7147871198b71cf56f00c154fcb4";
    const PENDING: &str = "004f70656e54696d657374616d7073000050726f6f6600bf89e2e884e89294010894123a0c616ed331745495394a1afa057c6e7147871198b71cf56f00c154fcb4f01000112233445566778899aabbccddeeff080083dfe30d2ef90c8e2e2d68747470733a2f2f616c6963652e6274632e63616c656e6461722e6f70656e74696d657374616d70732e6f7267";
    const BITCOIN: &str = "004f70656e54696d657374616d7073000050726f6f6600bf89e2e884e89294010894123a0c616ed331745495394a1afa057c6e7147871198b71cf56f00c154fcb4f01000112233445566778899aabbccddeeff08000588960d73d7190103c0c407";
    const BOTH: &str = "004f70656e54696d657374616d7073000050726f6f6600bf89e2e884e89294010894123a0c616ed331745495394a1afa057c6e7147871198b71cf56f00c154fcb4f01000112233445566778899aabbccddeeff08ff000588960d73d7190103c0c4070083dfe30d2ef90c8e2c2b68747470733a2f2f626f622e6274632e63616c656e6461722e6f70656e74696d657374616d70732e6f7267";

    fn unhex(text: &str) -> Vec<u8> {
        (0..text.len() / 2)
            .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
            .collect()
    }

    fn walker(rest: &[u8]) -> Walker<'_> {
        Walker {
            rest,
            bitcoin_heights: vec![],
            pending_calendars: vec![],
            other_attestations: 0,
        }
    }

    #[test]
    fn a_pending_proof_lists_its_calendar_and_is_not_complete() {
        let info = inspect_proof(&unhex(PENDING)).unwrap();
        assert_eq!(info.digest.to_string(), FILE_SHA256);
        assert_eq!(
            info.pending_calendars,
            ["https://alice.btc.calendar.opentimestamps.org"]
        );
        assert!(info.bitcoin_heights.is_empty());
        assert!(!info.is_complete());
    }

    #[test]
    fn a_bitcoin_proof_lists_its_block_and_is_complete() {
        let info = inspect_proof(&unhex(BITCOIN)).unwrap();
        assert_eq!(info.digest.to_string(), FILE_SHA256);
        assert_eq!(info.bitcoin_heights, [123_456]);
        assert!(info.pending_calendars.is_empty());
        assert!(info.is_complete());
    }

    #[test]
    fn a_forked_proof_is_complete_and_no_longer_shows_the_calendar_as_pending() {
        let info = inspect_proof(&unhex(BOTH)).unwrap();
        assert_eq!(info.bitcoin_heights, [123_456]);
        assert!(info.pending_calendars.is_empty());
        assert!(info.is_complete());
    }

    #[test]
    fn every_truncation_of_every_real_proof_is_refused() {
        for proof in [PENDING, BITCOIN, BOTH] {
            let proof = unhex(proof);
            for cut in 0..proof.len() {
                assert!(inspect_proof(&proof[..cut]).is_err(), "cut at {cut}");
            }
        }
    }

    #[test]
    fn trailing_bytes_are_refused() {
        let mut proof = unhex(PENDING);
        proof.push(0);
        assert_eq!(inspect_proof(&proof), Err(OtsError::Trailing));
    }

    #[test]
    fn the_wrong_magic_is_not_a_proof() {
        let mut proof = unhex(PENDING);
        proof[3] ^= 1;
        assert_eq!(inspect_proof(&proof), Err(OtsError::NotAProof));
        assert_eq!(inspect_proof(b""), Err(OtsError::NotAProof));
    }

    #[test]
    fn another_version_or_hash_is_refused() {
        let mut proof = unhex(PENDING);
        proof[MAGIC.len()] = 2;
        assert_eq!(inspect_proof(&proof), Err(OtsError::UnsupportedVersion));
        let mut proof = unhex(PENDING);
        proof[MAGIC.len() + 1] = 0x02; // SHA-1
        assert_eq!(inspect_proof(&proof), Err(OtsError::UnsupportedHash));
    }

    #[test]
    fn an_unknown_operation_is_refused() {
        let mut proof = unhex(PENDING);
        let at = MAGIC.len() + 2 + 32; // the first operation after the digest
        assert_eq!(proof[at], OP_APPEND);
        proof[at] = 0x42;
        assert_eq!(inspect_proof(&proof), Err(OtsError::UnknownOperation));
    }

    #[test]
    fn a_tree_with_no_attestation_is_refused() {
        // Header, then a lone SHA-256 whose continuation is another SHA-256, and so on, ending in
        // an attestation of an unknown kind is fine; ending in nothing is not.
        let mut proof = MAGIC.to_vec();
        proof.extend([1, OP_SHA256]);
        proof.extend([0u8; 32]);
        proof.push(OP_SHA256);
        assert_eq!(inspect_proof(&proof), Err(OtsError::Truncated));
    }

    #[test]
    fn deep_nesting_stops_at_the_limit_instead_of_the_stack() {
        let mut proof = MAGIC.to_vec();
        proof.extend([1, OP_SHA256]);
        proof.extend([0u8; 32]);
        proof.extend(std::iter::repeat_n(OP_SHA256, MAX_DEPTH + 50));
        assert_eq!(inspect_proof(&proof), Err(OtsError::TooDeep));
    }

    #[test]
    fn varuint_reads_the_reference_example_and_refuses_overflow() {
        // 123456 is c0 c4 07 in the reference library's output.
        assert_eq!(walker(&[0xc0, 0xc4, 0x07]).varuint(), Ok(123_456));
        assert_eq!(walker(&[0xff; 11]).varuint(), Err(OtsError::BadLength));
        assert_eq!(walker(&[0x80]).varuint(), Err(OtsError::Truncated));
    }

    #[test]
    fn an_operand_longer_than_the_format_allows_is_refused() {
        let mut proof = MAGIC.to_vec();
        proof.extend([1, OP_SHA256]);
        proof.extend([0u8; 32]);
        proof.push(OP_APPEND);
        proof.extend([0xff, 0xff, 0x03]); // varuint 65535
        assert_eq!(inspect_proof(&proof), Err(OtsError::BadLength));
    }

    #[test]
    fn a_calendar_address_with_odd_characters_is_refused() {
        let mut proof = unhex(PENDING);
        let last = proof.len() - 1;
        proof[last] = 0x01;
        assert_eq!(inspect_proof(&proof), Err(OtsError::BadCalendarAddress));
    }
}
