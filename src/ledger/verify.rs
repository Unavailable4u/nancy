// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ledger verifier (ADR-0003, "Verification").
//!
//! One function, [`verify_bytes`], holds every rule. `nancy ledger verify`, `nancy ledger head`
//! and every append go through it, so there is no second copy inside Nancy to drift from the
//! first. (The independent second verifier is `scripts/verify_ledger.py`, written from the ADR.)
//!
//! A line is accepted only if it is exactly `canonical(entry)` plus `\n`. That strictness is what
//! makes "change any single byte" detectable: a byte the parser would shrug off, such as extra
//! whitespace or an upper-case hex digit, still fails the comparison with the canonical form.

use std::fmt;

use serde_json::Value;

use super::canonical::canonical;
use super::entry::{Entry, EntryError, EventType, Hex32, Timestamp};

/// Which rule a ledger broke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// The file is empty: there is no genesis entry.
    Empty,
    /// The file does not end with a newline (a cut-off last line, or a missing final newline).
    NotNewlineTerminated,
    /// A line is not valid JSON, or is not valid UTF-8.
    NotJson,
    /// The entry does not have exactly the nine fields.
    WrongFields,
    /// The line is valid but is not byte for byte the canonical form of its entry.
    NotCanonical,
    UnsupportedVersion,
    /// `seq` is not the line number.
    SeqNotContiguous,
    BadTimestamp,
    /// A timestamp earlier than the entry before it.
    TimeWentBackwards,
    BadCaseId,
    BadEventType,
    BadActorRole,
    BadHash,
    /// `ledger_initialised` anywhere but seq 0, anything else at seq 0, or a genesis entry whose
    /// commitment is not all zeros.
    GenesisRule,
    /// `prev_hash` is not the previous entry's `entry_hash`.
    PrevHashMismatch,
    /// `entry_hash` does not recompute from the other fields.
    EntryHashMismatch,
}

/// The first problem found. `seq` is the position of the entry in the file (counting from 0),
/// which is the number the entry should carry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifyError {
    pub seq: u64,
    pub kind: ErrorKind,
    pub message: String,
}

impl fmt::Display for VerifyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "seq {}: {}", self.seq, self.message)
    }
}

impl std::error::Error for VerifyError {}

/// The last entry of a ledger: the value to publish or anchor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Head {
    pub seq: u64,
    pub entry_hash: Hex32,
    pub ts: Timestamp,
}

/// The outcome of walking a ledger.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    /// Entries that passed every check before the walk stopped.
    pub entries: u64,
    /// The last entry that passed. `None` when not even the genesis entry did.
    pub head: Option<Head>,
    pub error: Option<VerifyError>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.error.is_none()
    }
}

fn fail(seq: u64, kind: ErrorKind, message: impl Into<String>) -> VerifyError {
    VerifyError {
        seq,
        kind,
        message: message.into(),
    }
}

fn entry_error_kind(err: EntryError) -> ErrorKind {
    match err {
        EntryError::WrongFields => ErrorKind::WrongFields,
        EntryError::UnsupportedVersion => ErrorKind::UnsupportedVersion,
        EntryError::BadSeq => ErrorKind::SeqNotContiguous,
        EntryError::BadTimestamp => ErrorKind::BadTimestamp,
        EntryError::BadCaseId => ErrorKind::BadCaseId,
        EntryError::BadEventType | EntryError::ReservedEvent => ErrorKind::BadEventType,
        EntryError::BadActorRole => ErrorKind::BadActorRole,
        EntryError::BadHash => ErrorKind::BadHash,
        // Cannot happen for a line that already passed the canonical comparison.
        EntryError::Canon(_) => ErrorKind::NotCanonical,
    }
}

/// Check a whole ledger file, held in memory. Reports the first problem and stops there.
pub fn verify_bytes(raw: &[u8]) -> Report {
    let mut report = Report {
        entries: 0,
        head: None,
        error: None,
    };

    if raw.is_empty() {
        report.error = Some(fail(0, ErrorKind::Empty, "empty ledger: no genesis entry"));
        return report;
    }
    if raw.last() != Some(&b'\n') {
        // Name the entry that is cut off: the one after the last newline.
        let seq = raw.iter().filter(|&&b| b == b'\n').count() as u64;
        report.error = Some(fail(
            seq,
            ErrorKind::NotNewlineTerminated,
            "file must end with exactly one newline",
        ));
        return report;
    }

    // Everything before the final newline, split on newlines: one item per entry.
    let body = &raw[..raw.len() - 1];
    let mut prev_hash = Hex32::ZERO;
    let mut last_ts: Option<Timestamp> = None;

    for (index, line) in body.split(|&b| b == b'\n').enumerate() {
        let seq = index as u64;
        match check_line(seq, line, prev_hash, last_ts) {
            Ok(entry) => {
                prev_hash = entry.entry_hash;
                last_ts = Some(entry.ts);
                report.entries += 1;
                report.head = Some(Head {
                    seq,
                    entry_hash: entry.entry_hash,
                    ts: entry.ts,
                });
            }
            Err(err) => {
                report.error = Some(err);
                return report;
            }
        }
    }
    report
}

fn check_line(
    seq: u64,
    line: &[u8],
    prev_hash: Hex32,
    last_ts: Option<Timestamp>,
) -> Result<Entry, VerifyError> {
    let value: Value = serde_json::from_slice(line)
        .map_err(|_| fail(seq, ErrorKind::NotJson, "not valid JSON"))?;

    // Field set first, so a stray field gets a clear message before the canonical comparison.
    let entry = match Entry::from_value(&value) {
        Err(EntryError::WrongFields) => {
            return Err(fail(seq, ErrorKind::WrongFields, "wrong set of fields"))
        }
        other => other,
    };

    // The line must be exactly the canonical form of what it says. This also catches duplicate
    // keys (the parser keeps the last, so the canonical form is shorter) and any whitespace.
    match canonical(&value) {
        Ok(bytes) if bytes == line => {}
        _ => {
            return Err(fail(
                seq,
                ErrorKind::NotCanonical,
                "line is not the canonical form of its entry",
            ))
        }
    }

    let entry = entry.map_err(|err| fail(seq, entry_error_kind(err), err.to_string()))?;

    if entry.seq != seq {
        return Err(fail(seq, ErrorKind::SeqNotContiguous, "seq not contiguous"));
    }
    if let Some(previous) = last_ts {
        if entry.ts < previous {
            return Err(fail(
                seq,
                ErrorKind::TimeWentBackwards,
                "timestamp earlier than the entry before it",
            ));
        }
    }
    let is_genesis_event = entry.event_type == EventType::LedgerInitialised;
    if is_genesis_event != (seq == 0) {
        return Err(fail(
            seq,
            ErrorKind::GenesisRule,
            "ledger_initialised must be the first entry, and the first entry must be ledger_initialised",
        ));
    }
    if seq == 0 && entry.payload_commitment != Hex32::ZERO {
        return Err(fail(
            seq,
            ErrorKind::GenesisRule,
            "genesis commitment must be all zeros",
        ));
    }
    if entry.prev_hash != prev_hash {
        return Err(fail(
            seq,
            ErrorKind::PrevHashMismatch,
            "prev_hash does not link to the previous entry",
        ));
    }
    let recomputed = entry
        .recompute_hash()
        .map_err(|err| fail(seq, entry_error_kind(err), err.to_string()))?;
    if recomputed != entry.entry_hash {
        return Err(fail(
            seq,
            ErrorKind::EntryHashMismatch,
            "entry_hash does not recompute",
        ));
    }
    Ok(entry)
}
