// SPDX-License-Identifier: AGPL-3.0-or-later
//! The statement that gets time-stamped when a ledger head is anchored (Patch 14, ADR-0010).
//!
//! The stock OpenTimestamps client stamps *files*; it has no option for a bare digest (checked
//! with `ots stamp --help`, version 0.8.0). `openssl ts -query -data FILE` also works on files.
//! So that both routes work with the tools people already have, Nancy does not stamp the head
//! hash directly. It writes a tiny, fully deterministic text file that names the head, and the
//! hash of that file is what is stamped:
//!
//! ```text
//! nancy-ledger-head v1
//! seq: 12
//! entry_hash: 3f2a...(64 lowercase hex characters)
//! ```
//!
//! Three lines, each ending in a line feed, ASCII. Anyone holding a ledger can rebuild the file
//! for any of its entries and hash it, so a receipt can be checked without trusting Nancy: hash
//! the statement, compare with the receipt. The first line keeps a statement from being mistaken
//! for any other file. Only the hash of the statement ever leaves the machine, never the
//! statement, so the number of entries in the ledger is not disclosed either.

use super::hash::hash_bytes;
use crate::ledger::Hex32;

/// The first line of every statement. The version moves with the format.
pub const HEADER: &str = "nancy-ledger-head v1";

/// A ledger entry that was anchored: its position and its `entry_hash`. The `entry_hash` already
/// commits to `seq` (it is one of the fields hashed), so the pair names exactly one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Subject {
    pub seq: u64,
    pub entry_hash: Hex32,
}

impl Subject {
    /// The bytes that get stamped.
    pub fn statement(&self) -> String {
        format!(
            "{HEADER}\nseq: {}\nentry_hash: {}\n",
            self.seq, self.entry_hash
        )
    }

    /// SHA-256 of [`Subject::statement`]: the value in the receipt, the request and the proof.
    pub fn statement_hash(&self) -> Hex32 {
        hash_bytes(self.statement().as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_statement_is_exactly_three_lines() {
        let subject = Subject {
            seq: 12,
            entry_hash: Hex32::from_bytes([0xab; 32]),
        };
        assert_eq!(
            subject.statement(),
            format!(
                "nancy-ledger-head v1\nseq: 12\nentry_hash: {}\n",
                "ab".repeat(32)
            )
        );
    }

    #[test]
    fn the_hash_depends_on_both_fields() {
        let base = Subject {
            seq: 1,
            entry_hash: Hex32::from_bytes([1; 32]),
        };
        let other_seq = Subject { seq: 2, ..base };
        let other_hash = Subject {
            entry_hash: Hex32::from_bytes([2; 32]),
            ..base
        };
        assert_ne!(base.statement_hash(), other_seq.statement_hash());
        assert_ne!(base.statement_hash(), other_hash.statement_hash());
        assert_eq!(base.statement_hash(), base.statement_hash());
    }
}
