// SPDX-License-Identifier: AGPL-3.0-or-later
//! The payload store: one ciphertext file per record, kept apart from the ledger and the key
//! store (ADR-0004).
//!
//! It stores opaque bytes, the output of [`super::crypto::seal`], and knows nothing about keys.
//! That is the point: a copy of this directory alone is unreadable, and after a record's key is
//! destroyed, a surviving copy of its ciphertext is unreadable for good.
//!
//! Layout: a directory (mode 0700) with `payloads.meta` marking it, and
//! `<case-id>.<seq>.enc` per record.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};

use super::crypto::{MAX_PLAINTEXT_LEN, OVERHEAD};
use super::fsutil::{create_private_dir, read_limited, secure_remove, write_new_private};
use super::RecordId;

const META_FILE: &str = "payloads.meta";
const META_CONTENT: &[u8] = b"nancy payload store v1\n";

/// The largest file a payload store accepts or reads.
const MAX_FILE_LEN: usize = MAX_PLAINTEXT_LEN + OVERHEAD;

/// Why a payload store operation failed.
#[derive(Debug)]
pub enum PayloadError {
    Io {
        action: &'static str,
        source: io::Error,
    },
    /// The directory is not a Nancy payload store (no `payloads.meta`).
    NotAPayloadStore,
    /// A ciphertext already exists for this record id. Nothing is overwritten.
    AlreadyExists,
    /// No ciphertext for this record id: never stored here, or already deleted.
    NotFound,
    /// The value to store is larger than any sealed payload can be.
    TooLarge,
}

impl fmt::Display for PayloadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PayloadError::Io { action, source } => write!(f, "cannot {action}: {source}"),
            PayloadError::NotAPayloadStore => write!(
                f,
                "that directory is not a Nancy payload store (no payloads.meta)"
            ),
            PayloadError::AlreadyExists => write!(
                f,
                "a ciphertext already exists for this record id; nothing was overwritten"
            ),
            PayloadError::NotFound => {
                write!(f, "the payload store has no ciphertext for this record")
            }
            PayloadError::TooLarge => write!(f, "the ciphertext is larger than a payload can be"),
        }
    }
}

impl std::error::Error for PayloadError {}

fn io_err(action: &'static str) -> impl FnOnce(io::Error) -> PayloadError {
    move |source| PayloadError::Io { action, source }
}

/// A payload store directory.
#[derive(Debug, Clone)]
pub struct PayloadStore {
    dir: PathBuf,
}

impl PayloadStore {
    /// Create a new, empty payload store at `path`. Fails if the directory exists.
    pub fn create(path: impl Into<PathBuf>) -> Result<PayloadStore, PayloadError> {
        let dir = path.into();
        create_private_dir(&dir).map_err(io_err("create the payload store directory"))?;
        if let Err(source) = write_new_private(&dir.join(META_FILE), META_CONTENT) {
            let _ = std::fs::remove_dir(&dir); // so that create can be retried
            return Err(PayloadError::Io {
                action: "write the payload store marker",
                source,
            });
        }
        Ok(PayloadStore { dir })
    }

    /// Open an existing payload store.
    pub fn open(path: impl Into<PathBuf>) -> Result<PayloadStore, PayloadError> {
        let dir = path.into();
        match read_limited(&dir.join(META_FILE), META_CONTENT.len()) {
            Ok(content) if content == META_CONTENT => Ok(PayloadStore { dir }),
            Ok(_) => Err(PayloadError::NotAPayloadStore),
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                Err(PayloadError::NotAPayloadStore)
            }
            Err(err) if err.kind() == io::ErrorKind::InvalidData => {
                Err(PayloadError::NotAPayloadStore)
            }
            Err(source) => Err(PayloadError::Io {
                action: "read the payload store marker",
                source,
            }),
        }
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// Store a record's ciphertext. Refuses to overwrite: a record is written once.
    pub fn put(&self, id: &RecordId, ciphertext: &[u8]) -> Result<(), PayloadError> {
        if ciphertext.len() > MAX_FILE_LEN {
            return Err(PayloadError::TooLarge);
        }
        match write_new_private(&self.file_path(id), ciphertext) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                Err(PayloadError::AlreadyExists)
            }
            Err(source) => Err(PayloadError::Io {
                action: "write a ciphertext file",
                source,
            }),
        }
    }

    /// Read a record's ciphertext.
    pub fn get(&self, id: &RecordId) -> Result<Vec<u8>, PayloadError> {
        match read_limited(&self.file_path(id), MAX_FILE_LEN) {
            Ok(bytes) => Ok(bytes),
            Err(err) if err.kind() == io::ErrorKind::NotFound => Err(PayloadError::NotFound),
            Err(source) => Err(PayloadError::Io {
                action: "read a ciphertext file",
                source,
            }),
        }
    }

    /// Overwrite a record's ciphertext with zeros and remove it. `Ok(false)` if there was none,
    /// so deleting twice is not an error.
    pub fn delete(&self, id: &RecordId) -> Result<bool, PayloadError> {
        secure_remove(&self.file_path(id)).map_err(io_err("overwrite and remove a ciphertext file"))
    }

    fn file_path(&self, id: &RecordId) -> PathBuf {
        self.dir.join(format!("{}.enc", id.file_stem()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::CaseId;

    fn store() -> (tempfile::TempDir, PayloadStore) {
        let dir = tempfile::tempdir().unwrap();
        let store = PayloadStore::create(dir.path().join("payloads")).unwrap();
        (dir, store)
    }

    fn id(seq: u64) -> RecordId {
        RecordId::new(CaseId::random().unwrap(), seq)
    }

    #[test]
    fn put_get_delete() {
        let (_dir, store) = store();
        let id = id(1);
        store.put(&id, b"opaque bytes").unwrap();
        assert_eq!(store.get(&id).unwrap(), b"opaque bytes");
        assert!(store.delete(&id).unwrap());
        assert!(matches!(store.get(&id).err(), Some(PayloadError::NotFound)));
        assert!(!store.delete(&id).unwrap());
    }

    #[test]
    fn put_never_overwrites() {
        let (_dir, store) = store();
        let id = id(1);
        store.put(&id, b"first").unwrap();
        assert!(matches!(
            store.put(&id, b"second").err(),
            Some(PayloadError::AlreadyExists)
        ));
        assert_eq!(store.get(&id).unwrap(), b"first");
    }

    #[test]
    fn records_do_not_touch_each_other() {
        let (_dir, store) = store();
        let case = CaseId::random().unwrap();
        let (a, b) = (RecordId::new(case, 1), RecordId::new(case, 2));
        store.put(&a, b"a").unwrap();
        store.put(&b, b"b").unwrap();
        store.delete(&a).unwrap();
        assert_eq!(store.get(&b).unwrap(), b"b");
    }

    #[test]
    fn a_directory_without_the_marker_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            PayloadStore::open(dir.path()).err(),
            Some(PayloadError::NotAPayloadStore)
        ));
        let (_keep, store) = store();
        assert!(PayloadStore::open(store.path()).is_ok());
    }

    #[test]
    fn oversized_ciphertexts_are_refused() {
        let (_dir, store) = store();
        let big = vec![0u8; MAX_FILE_LEN + 1];
        assert!(matches!(
            store.put(&id(1), &big).err(),
            Some(PayloadError::TooLarge)
        ));
    }
}
