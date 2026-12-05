// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crypto-shredding (Patch 07, ADR-0004): destroy a record while the ledger still verifies.
//!
//! Each record has its own random key `K_r` and salt `S_r`. The payload is encrypted with
//! AES-256-GCM under `K_r` and stored in a **payload store**; the ledger holds only the salted
//! commitment. `K_r` and `S_r` live in a **key store**, each wrapped under a key derived from
//! one master key (the KEK). To shred a record, destroy its key, salt and ciphertext and append
//! a `record_shredded` event. The chain stays valid because entries never contained content.
//!
//! * [`secret`]: [`DataKey`], [`Salt`] and [`Kek`], with no `Debug` or `Display` (red line 11).
//! * [`crypto`]: [`seal`] and [`open`], AES-256-GCM with a fresh nonce for every call.
//! * [`keystore`]: [`KeyStore`], one wrapped-key file per record.
//! * [`payloads`]: [`PayloadStore`], one ciphertext file per record.
//! * [`shred`]: the operations that tie the ledger and both stores together.
//! * [`rotate`]: [`rotate_kek`], a new KEK and a new key store for the same records.
//! * [`demo`]: `nancy shred demo`, a synthetic run from start to finish.
//!
//! **This is not legal deletion.** Whether destroying a key counts as deletion in law is an
//! open question for Kamanau's lawyers (open question 7). Backups, copies and exports outside
//! Nancy are out of reach. Read `docs/security/shredding-limits.md` before relying on any of it.

use std::fmt;
use std::str::FromStr;

use crate::ledger::{CaseId, StoreError};

pub mod crypto;
pub mod demo;
mod fsutil;
pub mod keystore;
pub mod payloads;
pub mod rotate;
pub mod secret;
// The file name `shred.rs` is the one Patch 07 asks for; the lint objects to the repeat.
#[allow(clippy::module_inception)]
pub mod shred;

pub use crypto::{open, seal, CryptoError};
pub use keystore::{Destroyed, KeyStore, KeyStoreError, RecordKeys};
pub use payloads::{PayloadError, PayloadStore};
pub use rotate::{rotate_kek, RotateError, Rotation};
pub use secret::{DataKey, Kek, KekError, Salt};
pub use shred::{
    append_with_payload, append_with_payload_guarded, is_shredded, read_payload, read_payload_from,
    record_aad, replay_shredded, shred_record, Appended, GuardedError, Payload, ReplayReport,
    Shredded,
};

/// Names one record: the ledger entry that carries its commitment, by case and position.
///
/// Written `<case-id>:<seq>`, for example `9f2c1b7a-3d4e-4a5b-8c6d-7e8f9a0b1c2d:3`. Both parts
/// are already in the ledger, so the identifier reveals nothing the ledger does not.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecordId {
    case_id: CaseId,
    seq: u64,
}

impl RecordId {
    pub fn new(case_id: CaseId, seq: u64) -> RecordId {
        RecordId { case_id, seq }
    }

    pub fn case_id(&self) -> CaseId {
        self.case_id
    }

    pub fn seq(&self) -> u64 {
        self.seq
    }

    /// The part of a file name that identifies the record. Built only from a validated case id
    /// and a number, so it can never contain a path separator or `..`.
    pub(crate) fn file_stem(&self) -> String {
        format!("{}.{}", self.case_id, self.seq)
    }
}

impl fmt::Display for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.case_id, self.seq)
    }
}

impl fmt::Debug for RecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "RecordId({self})")
    }
}

/// The text is not a record id.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadRecordId;

impl fmt::Display for BadRecordId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "a record id is a case id and an entry number joined by a colon, such as \
             9f2c1b7a-3d4e-4a5b-8c6d-7e8f9a0b1c2d:3 (the `record id` printed by `nancy shred add`)"
        )
    }
}

impl std::error::Error for BadRecordId {}

impl FromStr for RecordId {
    type Err = BadRecordId;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        let (case, seq) = text.split_once(':').ok_or(BadRecordId)?;
        let case_id: CaseId = case.parse().map_err(|_| BadRecordId)?;
        // Plain decimal only: no sign, no spaces, no leading zeros (so one record has one name).
        let plain = !seq.is_empty()
            && seq.bytes().all(|b| b.is_ascii_digit())
            && (seq == "0" || !seq.starts_with('0'));
        if !plain {
            return Err(BadRecordId);
        }
        let seq: u64 = seq.parse().map_err(|_| BadRecordId)?;
        Ok(RecordId { case_id, seq })
    }
}

/// Why a shredding operation failed. No message contains key, salt, payload or ciphertext
/// bytes (red line 11).
#[derive(Debug)]
pub enum ShredError {
    Ledger(StoreError),
    Keys(KeyStoreError),
    Payloads(PayloadError),
    Crypto(CryptoError),
    /// The payload cannot be written in canonical form (a float, a number out of range, nesting
    /// too deep). The message names the rule, never the value.
    Canon(crate::ledger::canonical::CanonError),
    /// The ledger has no entry for this record id: no such `seq`, or it belongs to another case.
    NoSuchEntry(RecordId),
    /// The entry exists but carries no payload: the genesis entry, or a `record_shredded` event.
    NotAPayloadEntry(RecordId),
    /// The record was shredded. Its key and ciphertext are destroyed and cannot be read.
    Shredded(RecordId),
    /// The key store has no key for this record: it is not a payload record, or this is the
    /// wrong key store.
    NoKeys(RecordId),
    /// The payload decrypted, but its commitment is not the one in the ledger.
    CommitmentMismatch(RecordId),
    /// A payload was decrypted but is not valid JSON.
    NotJson(RecordId),
    /// `record_shredded` events are written by `shred_record`, not by `append_with_payload`.
    ReservedEvent,
    /// The KEK file is inside the key store or the payload store (red line 15).
    KekInsideStore,
}

impl fmt::Display for ShredError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShredError::Ledger(err) => write!(f, "{err}"),
            ShredError::Keys(err) => write!(f, "{err}"),
            ShredError::Payloads(err) => write!(f, "{err}"),
            ShredError::Crypto(err) => write!(f, "{err}"),
            ShredError::Canon(err) => write!(f, "{err}"),
            ShredError::NoSuchEntry(id) => write!(
                f,
                "the ledger has no entry for record {id}: check the case id and the number"
            ),
            ShredError::NotAPayloadEntry(id) => write!(
                f,
                "record {id} is the genesis entry or a record_shredded event; it holds no payload"
            ),
            ShredError::Shredded(id) => write!(
                f,
                "record {id} was shredded: its key, salt and ciphertext were destroyed, so it \
                 cannot be read"
            ),
            ShredError::NoKeys(id) => write!(
                f,
                "the key store has no key for record {id}: that entry carries no payload, or \
                 this is the wrong key store"
            ),
            ShredError::CommitmentMismatch(id) => write!(
                f,
                "record {id} decrypted, but its commitment does not match the ledger's: the \
                 stored key, salt or payload is not the one that was committed"
            ),
            ShredError::NotJson(id) => {
                write!(
                    f,
                    "record {id} decrypted, but its content is not valid JSON"
                )
            }
            ShredError::ReservedEvent => write!(
                f,
                "record_shredded events are written by shredding a record, not by adding one"
            ),
            ShredError::KekInsideStore => write!(
                f,
                "the KEK file is inside the key store or the payload store, so every backup of \
                 that directory carries it; move it to a directory of its own"
            ),
        }
    }
}

impl std::error::Error for ShredError {}

impl From<StoreError> for ShredError {
    fn from(err: StoreError) -> Self {
        ShredError::Ledger(err)
    }
}

impl From<KeyStoreError> for ShredError {
    fn from(err: KeyStoreError) -> Self {
        ShredError::Keys(err)
    }
}

impl From<PayloadError> for ShredError {
    fn from(err: PayloadError) -> Self {
        ShredError::Payloads(err)
    }
}

impl From<CryptoError> for ShredError {
    fn from(err: CryptoError) -> Self {
        ShredError::Crypto(err)
    }
}

impl From<crate::ledger::canonical::CanonError> for ShredError {
    fn from(err: crate::ledger::canonical::CanonError) -> Self {
        ShredError::Canon(err)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn record_ids_round_trip() {
        let case = CaseId::random().unwrap();
        for seq in [0u64, 1, 9, 10, 12_345, u64::MAX] {
            let id = RecordId::new(case, seq);
            assert_eq!(id.to_string().parse::<RecordId>().unwrap(), id);
        }
    }

    #[test]
    fn record_ids_have_exactly_one_spelling() {
        let case = CaseId::random().unwrap();
        for bad in [
            format!("{case}"),
            format!("{case}:"),
            format!("{case}:+3"),
            format!("{case}:-3"),
            format!("{case}:03"),
            format!("{case}: 3"),
            format!("{case}:3 "),
            format!("{case}:3:4"),
            format!("{case}:18446744073709551616"),
            format!("{}:3", case.to_string().to_uppercase()),
            ":3".to_string(),
            "3".to_string(),
            String::new(),
        ] {
            assert_eq!(bad.parse::<RecordId>(), Err(BadRecordId), "{bad:?}");
        }
    }

    #[test]
    fn file_stems_cannot_escape_a_directory() {
        let id = RecordId::new(CaseId::random().unwrap(), 42);
        let stem = id.file_stem();
        assert!(stem
            .chars()
            .all(|c| c.is_ascii_hexdigit() || c == '-' || c == '.'));
        assert!(!stem.contains(".."));
    }
}
