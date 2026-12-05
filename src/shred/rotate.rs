// SPDX-License-Identifier: AGPL-3.0-or-later
//! KEK rotation (Patch 20, ADR-0016): wrap every record's keys under a new KEK, in a new key
//! store, and retire the old one.
//!
//! Records are not re-encrypted: each record keeps its own `K_r` and `S_r`, so the payload store
//! and the ledger do not change. Only the wrapping changes.
//!
//! **Nothing is destroyed here.** The old store and the old KEK stay on disk, so that a rotation
//! that went wrong can be undone. Rotation only closes the "an old copy of a shredded key
//! survived" gap after a person has destroyed the old KEK and every copy of the old key store
//! (`docs/operations/key-management.md`).
//!
//! The ledger is believed over the old store, as everywhere else: a key the ledger says was
//! shredded (a restored backup, an interrupted shred) is not carried over.
//!
//! While it runs, the ledger is held with a shared lock, so nothing is appended, and the old key
//! store with an exclusive one, so nothing is added to it or destroyed in it. If any step fails,
//! the new store and the new KEK are removed and the old store is left as it was.

use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::path::{Path, PathBuf};

use super::keystore::{Held, KeyStore, KeyStoreError};
use super::secret::{Kek, KekError};
use super::shred::is_shredded;
use super::RecordId;
use crate::ledger::{Entry, EventType, Ledger, StoreError};

/// What a rotation did. Counts only: nothing about any record's content.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Rotation {
    /// Records whose keys are now wrapped under the new KEK.
    pub carried: usize,
    /// Of those, records the ledger has no payload entry for: what an interrupted add leaves, or
    /// a ledger older than the store.
    pub unrecorded: usize,
    /// Shredded records, carried over as markers only.
    pub shredded: usize,
    /// Of those, records whose key was still in the old store and was left behind.
    pub left_behind: usize,
    /// Files in the old store that are not key store files. They were not copied.
    pub other_files: usize,
}

/// Why a rotation did not happen. The old store and KEK are unchanged in every case.
#[derive(Debug)]
pub enum RotateError {
    Ledger(StoreError),
    Keys(KeyStoreError),
    Kek(KekError),
    /// The new key store or the new KEK file is already there.
    Exists(PathBuf),
    /// The new KEK file would sit inside a key store (red line 15).
    KekInsideStore,
    /// The old store holds keys, and the ledger has an entry for none of them.
    WrongLedger,
    /// A key read back from the new store is not the key that was written.
    CheckFailed(RecordId),
}

impl fmt::Display for RotateError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RotateError::Ledger(err) => err.fmt(f),
            RotateError::Keys(err) => err.fmt(f),
            RotateError::Kek(err) => err.fmt(f),
            RotateError::Exists(path) => write!(
                f,
                "{} already exists; a rotation writes only new files",
                path.display()
            ),
            RotateError::KekInsideStore => write!(
                f,
                "the new KEK file would be inside a key store; keep it apart from every backup \
                 of the keys"
            ),
            RotateError::WrongLedger => write!(
                f,
                "the key store holds keys, but this ledger has an entry for none of them: it is \
                 the wrong ledger, or a much older copy"
            ),
            RotateError::CheckFailed(id) => write!(
                f,
                "the new key store did not give back the keys of record {id}; nothing was changed"
            ),
        }
    }
}

impl std::error::Error for RotateError {}

impl From<KeyStoreError> for RotateError {
    fn from(err: KeyStoreError) -> Self {
        RotateError::Keys(err)
    }
}

/// Make a new KEK at `new_kek`, a new key store at `new_store` holding every live record's keys
/// wrapped under it, and retire `old`. Neither new path may exist.
pub fn rotate_kek(
    ledger: &Ledger,
    old: &KeyStore,
    new_store: &Path,
    new_kek: &Path,
) -> Result<Rotation, RotateError> {
    for path in [new_store, new_kek] {
        if path.symlink_metadata().is_ok() {
            return Err(RotateError::Exists(path.to_path_buf()));
        }
    }
    if is_inside(new_kek, old.path()) || new_kek.starts_with(new_store) {
        return Err(RotateError::KekInsideStore);
    }
    ledger
        .with_entries_locked(|entries| rotate_locked(entries, old, new_store, new_kek))
        .map_err(RotateError::Ledger)?
}

/// Whether the file at `path` (which need not exist yet) is somewhere under the directory `dir`,
/// after resolving links.
pub fn is_inside(path: &Path, dir: &Path) -> bool {
    let parent = match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    };
    let resolved = fs::canonicalize(path).or_else(|_| fs::canonicalize(parent));
    match (resolved, fs::canonicalize(dir)) {
        (Ok(path), Ok(dir)) => path.starts_with(dir),
        _ => false,
    }
}

fn rotate_locked(
    entries: &[Entry],
    old: &KeyStore,
    new_store: &Path,
    new_kek: &Path,
) -> Result<Rotation, RotateError> {
    let _guard = old.rotation_guard()?;
    let (held, other_files) = old.listing()?;

    // The entries that can carry a payload, by record id.
    let recorded: BTreeMap<String, &Entry> = entries
        .iter()
        .filter(|entry| {
            !matches!(
                entry.event_type,
                EventType::LedgerInitialised | EventType::RecordShredded
            )
        })
        .map(|entry| (RecordId::new(entry.case_id, entry.seq).to_string(), entry))
        .collect();
    let any_key = held.iter().any(|record| record.has_key);
    let any_known = held
        .iter()
        .any(|record| recorded.contains_key(&record.id.to_string()));
    if any_key && !any_known {
        return Err(RotateError::WrongLedger);
    }

    let kek = Kek::create(new_kek).map_err(RotateError::Kek)?;
    let new = match KeyStore::create(new_store, kek) {
        Ok(new) => new,
        Err(err) => {
            let _ = fs::remove_file(new_kek);
            return Err(err.into());
        }
    };
    let outcome = carry(entries, &recorded, &held, old, &new).and_then(|mut report| {
        report.other_files = other_files;
        old.retire()?;
        Ok(report)
    });
    if outcome.is_err() {
        new.discard_store();
        let _ = fs::remove_file(new_kek);
    }
    outcome
}

fn carry(
    entries: &[Entry],
    recorded: &BTreeMap<String, &Entry>,
    held: &[Held],
    old: &KeyStore,
    new: &KeyStore,
) -> Result<Rotation, RotateError> {
    let mut report = Rotation::default();
    for record in held {
        let entry = recorded.get(&record.id.to_string());
        let gone = record.has_marker || entry.is_some_and(|entry| is_shredded(entries, entry));
        if gone {
            new.mark_shredded(&record.id)?;
            report.shredded += 1;
            if record.has_key {
                report.left_behind += 1;
            }
            continue;
        }
        let keys = old.get(&record.id)?;
        new.adopt(&record.id, &keys)?;
        let back = new.get(&record.id)?;
        if back.key().expose() != keys.key().expose()
            || back.salt().expose() != keys.salt().expose()
        {
            return Err(RotateError::CheckFailed(record.id));
        }
        report.carried += 1;
        if entry.is_none() {
            report.unrecorded += 1;
        }
    }
    Ok(report)
}
