// SPDX-License-Identifier: AGPL-3.0-or-later
//! The key store: every record's key `K_r` and salt `S_r`, wrapped under the KEK (ADR-0004).
//!
//! A key store is a directory (mode 0700) holding:
//!
//! * `keystore.meta`: a check value sealed under the KEK, so a wrong KEK is reported as such when
//!   the store is opened rather than as a damaged file later;
//! * `<case-id>.<seq>.key`: one file per record, [`seal`]ed `K_r || S_r` (96 bytes);
//! * `<case-id>.<seq>.shredded`: an empty marker left when a record is destroyed, so a read can
//!   say "shredded" instead of "not found", and the same record id can never get new keys;
//! * `keystore.retired`: left by a KEK rotation ([`super::rotate`]). A retired store is not
//!   opened or written again.
//!
//! **Why a file per record:** destroying a record then means overwriting and unlinking its own
//! small file, instead of rewriting a store that holds every other record's keys. No other
//! record is touched, there is no whole-store rewrite to get half-done, and two processes working
//! on different records cannot undo each other.
//!
//! Each record's wrapping key is derived from the KEK with HKDF-SHA256, with the record id in
//! the `info` input, so no two records are wrapped under the same key, and the record id is in
//! the associated data, so a key file copied onto another record's name does not unwrap.
//!
//! Residual risk, stated plainly: a wrapped key is only as destroyed as its file. On a journaling,
//! copy-on-write or flash medium, or in a backup, an old copy of a wrapped key can survive
//! the overwrite, and it opens with the KEK. Rotating the KEK after shredding ([`super::rotate`])
//! and then destroying the old KEK and every copy of the old store closes that gap
//! (`docs/security/shredding-limits.md`).

use std::collections::BTreeMap;
use std::fmt;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};

use zeroize::Zeroizing;

use super::crypto::{open, seal, CryptoError};
use super::fsutil::{create_private_dir, read_limited, secure_remove, write_new_private};
use super::secret::{DataKey, Kek, Salt, KEY_LEN, SALT_LEN};
use super::RecordId;
use crate::ledger::CaseId;

const META_FILE: &str = "keystore.meta";
const RETIRED_FILE: &str = "keystore.retired";
const META_AAD: &[u8] = b"nancy:keystore-check:v1\n";
const META_PLAINTEXT: &[u8] = b"nancy key store v1";
const WRAP_DOMAIN: &[u8] = b"nancy:keywrap:v1\n";

/// A key file is `OVERHEAD + KEY_LEN + SALT_LEN` bytes; allow a little room, refuse anything
/// of another order of magnitude.
const MAX_KEY_FILE_LEN: usize = 4096;

/// The keys of one record. Holds secrets: no `Debug`, no `Display`, wiped on drop.
pub struct RecordKeys {
    key: DataKey,
    salt: Salt,
}

impl RecordKeys {
    /// The data key `K_r`.
    pub fn key(&self) -> &DataKey {
        &self.key
    }

    /// The salt `S_r`.
    pub fn salt(&self) -> &Salt {
        &self.salt
    }
}

/// What a key store holds for one record, by file name.
pub(super) struct Held {
    pub(super) id: RecordId,
    pub(super) has_key: bool,
    pub(super) has_marker: bool,
}

/// `<case-id>.<seq>.key` or `.shredded`: the record, and whether it is the marker. `None` for any
/// other name.
fn parse_file_name(name: &str) -> Option<(RecordId, bool)> {
    let (stem, is_marker) = match name.strip_suffix(".key") {
        Some(stem) => (stem, false),
        None => (name.strip_suffix(".shredded")?, true),
    };
    let (case, seq) = stem.rsplit_once('.')?;
    let id = format!("{case}:{seq}").parse().ok()?;
    Some((id, is_marker))
}

/// What [`KeyStore::destroy`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destroyed {
    /// The key file was overwritten and removed by this call.
    Now,
    /// It was destroyed earlier; nothing was left to remove.
    AlreadyShredded,
}

/// Why a key store operation failed.
#[derive(Debug)]
pub enum KeyStoreError {
    Io {
        action: &'static str,
        source: io::Error,
    },
    /// The directory is not a Nancy key store (no readable `keystore.meta`).
    NotAKeyStore,
    /// The KEK does not open this store's check value.
    WrongKek,
    /// A key file, or the check value, is the wrong size, or was modified. (The KEK has already
    /// been shown to be right by then, so a bad tag means the file changed.)
    Damaged,
    /// Keys, or a shredded marker, already exist for this record id.
    AlreadyExists,
    /// No keys and no shredded marker for this record id.
    NotFound,
    /// The record was destroyed.
    Shredded,
    /// A KEK rotation replaced this store.
    Retired,
    RandomUnavailable,
}

impl fmt::Display for KeyStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyStoreError::Io { action, source } => write!(f, "cannot {action}: {source}"),
            KeyStoreError::NotAKeyStore => {
                write!(
                    f,
                    "that directory is not a Nancy key store (no keystore.meta)"
                )
            }
            KeyStoreError::WrongKek => {
                write!(f, "the KEK does not open this key store: wrong KEK file")
            }
            KeyStoreError::Damaged => write!(
                f,
                "a key file is damaged or was modified, so its keys cannot be unwrapped"
            ),
            KeyStoreError::AlreadyExists => write!(
                f,
                "keys already exist for this record id (an earlier add may have been \
                 interrupted); nothing was changed"
            ),
            KeyStoreError::NotFound => write!(f, "the key store has no keys for this record"),
            KeyStoreError::Shredded => write!(f, "the keys for this record were destroyed"),
            KeyStoreError::Retired => write!(
                f,
                "this key store was retired by a KEK rotation: use the new key store and the new \
                 KEK (docs/operations/key-management.md)"
            ),
            KeyStoreError::RandomUnavailable => {
                write!(f, "the operating system could not supply random bytes")
            }
        }
    }
}

impl std::error::Error for KeyStoreError {}

fn io_err(action: &'static str) -> impl FnOnce(io::Error) -> KeyStoreError {
    move |source| KeyStoreError::Io { action, source }
}

/// A key store directory opened with its KEK.
pub struct KeyStore {
    dir: PathBuf,
    kek: Kek,
}

// By hand, so the KEK can never be printed by a `{:?}` somewhere up the stack.
impl fmt::Debug for KeyStore {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("KeyStore")
            .field("dir", &self.dir)
            .finish_non_exhaustive()
    }
}

impl KeyStore {
    /// Create a new, empty key store at `path`. Fails if the directory exists.
    pub fn create(path: impl Into<PathBuf>, kek: Kek) -> Result<KeyStore, KeyStoreError> {
        let dir = path.into();
        create_private_dir(&dir).map_err(io_err("create the key store directory"))?;
        let store = KeyStore { dir, kek };
        let check = seal(&store.meta_key(), META_AAD, META_PLAINTEXT).map_err(map_crypto)?;
        if let Err(source) = write_new_private(&store.dir.join(META_FILE), &check) {
            let _ = fs::remove_dir(&store.dir); // so that create can be retried
            return Err(KeyStoreError::Io {
                action: "write the key store check value",
                source,
            });
        }
        Ok(store)
    }

    /// Open an existing key store, checking the KEK against the store's check value.
    pub fn open(path: impl Into<PathBuf>, kek: Kek) -> Result<KeyStore, KeyStoreError> {
        let store = KeyStore {
            dir: path.into(),
            kek,
        };
        let check = match read_limited(&store.dir.join(META_FILE), MAX_KEY_FILE_LEN) {
            Ok(check) => check,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Err(KeyStoreError::NotAKeyStore)
            }
            Err(source) => {
                return Err(KeyStoreError::Io {
                    action: "read the key store check value",
                    source,
                })
            }
        };
        match open(&store.meta_key(), META_AAD, &check) {
            Ok(plain) if plain.as_slice() == META_PLAINTEXT => {
                if store.is_retired() {
                    return Err(KeyStoreError::Retired);
                }
                Ok(store)
            }
            Ok(_) | Err(CryptoError::DecryptFailed) => Err(KeyStoreError::WrongKek),
            Err(CryptoError::Malformed) => Err(KeyStoreError::NotAKeyStore),
            Err(err) => Err(map_crypto(err)),
        }
    }

    pub fn path(&self) -> &Path {
        &self.dir
    }

    /// Make and store fresh keys `K_r` and `S_r` for the record at `(case_id, seq)`. Refuses if
    /// the record already has keys or was ever shredded: a record id never gets keys twice.
    pub fn new_record_keys(&self, case_id: CaseId, seq: u64) -> Result<RecordKeys, KeyStoreError> {
        let id = RecordId::new(case_id, seq);
        let _guard = self.writer_guard()?;
        if self.marker_path(&id).exists() || self.key_path(&id).exists() {
            return Err(KeyStoreError::AlreadyExists);
        }
        let key = DataKey::generate().map_err(|_| KeyStoreError::RandomUnavailable)?;
        let salt = Salt::generate().map_err(|_| KeyStoreError::RandomUnavailable)?;
        self.write_keys(&id, &key, &salt)?;
        Ok(RecordKeys { key, salt })
    }

    /// Unwrap and return a record's keys. `Shredded` if they were destroyed, `NotFound` if this
    /// store never held them.
    pub fn get(&self, id: &RecordId) -> Result<RecordKeys, KeyStoreError> {
        if self.marker_path(id).exists() {
            return Err(KeyStoreError::Shredded);
        }
        let wrapped = match read_limited(&self.key_path(id), MAX_KEY_FILE_LEN) {
            Ok(wrapped) => wrapped,
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                return Err(KeyStoreError::NotFound)
            }
            Err(source) => {
                return Err(KeyStoreError::Io {
                    action: "read a key file",
                    source,
                })
            }
        };
        let plain = open(&self.wrap_key(id), &wrap_context(id), &wrapped)
            .map_err(|_| KeyStoreError::Damaged)?;
        if plain.len() != KEY_LEN + SALT_LEN {
            return Err(KeyStoreError::Damaged);
        }
        let (key_bytes, salt_bytes) = plain.split_at(KEY_LEN);
        let key: [u8; KEY_LEN] = key_bytes.try_into().map_err(|_| KeyStoreError::Damaged)?;
        let salt: [u8; SALT_LEN] = salt_bytes.try_into().map_err(|_| KeyStoreError::Damaged)?;
        Ok(RecordKeys {
            key: DataKey::from_bytes(key),
            salt: Salt::from_bytes(salt),
        })
    }

    /// Destroy a record's keys: leave the shredded marker first, so reads refuse at once, then
    /// overwrite and remove the key file. Safe to repeat: a second call reports
    /// [`Destroyed::AlreadyShredded`]. `NotFound` if the store never held this record.
    pub fn destroy(&self, id: &RecordId) -> Result<Destroyed, KeyStoreError> {
        let _guard = self.writer_guard()?;
        let key_path = self.key_path(id);
        let marker = self.marker_path(id);
        let has_key = key_path.exists();
        if !has_key && !marker.exists() {
            return Err(KeyStoreError::NotFound);
        }
        match write_new_private(&marker, b"") {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
            Err(source) => {
                return Err(KeyStoreError::Io {
                    action: "write the shredded marker",
                    source,
                })
            }
        }
        let removed =
            secure_remove(&key_path).map_err(io_err("overwrite and remove a key file"))?;
        Ok(if removed {
            Destroyed::Now
        } else {
            Destroyed::AlreadyShredded
        })
    }

    /// Remove keys that were made but never committed to the ledger (an add that failed part
    /// way). Leaves no marker, because the record id was never used. Never call this for a
    /// record that has a ledger entry: that is what [`KeyStore::destroy`] is for.
    pub(crate) fn discard_unused(&self, id: &RecordId) -> Result<(), KeyStoreError> {
        secure_remove(&self.key_path(id))
            .map(|_| ())
            .map_err(io_err("remove an unused key file"))
    }

    fn is_retired(&self) -> bool {
        self.dir.join(RETIRED_FILE).exists()
    }

    /// Take the store's lock (on `keystore.meta`), shared or exclusive, and refuse a retired
    /// store. The lock is released when the returned file is dropped.
    fn guard(&self, exclusive: bool) -> Result<File, KeyStoreError> {
        let file = File::open(self.dir.join(META_FILE)).map_err(io_err("open the key store"))?;
        if exclusive {
            file.lock()
        } else {
            file.lock_shared()
        }
        .map_err(io_err("lock the key store"))?;
        // Looked at under the lock: a rotation that held it has finished by now.
        if self.is_retired() {
            return Err(KeyStoreError::Retired);
        }
        Ok(file)
    }

    /// For anything that adds or destroys keys. Many writers may hold it; a rotation excludes
    /// them all.
    fn writer_guard(&self) -> Result<File, KeyStoreError> {
        self.guard(false)
    }

    /// For a rotation: nothing is added to or destroyed in this store while it is held.
    pub(super) fn rotation_guard(&self) -> Result<File, KeyStoreError> {
        self.guard(true)
    }

    /// Mark this store as replaced. Call only while holding [`KeyStore::rotation_guard`].
    pub(super) fn retire(&self) -> Result<(), KeyStoreError> {
        write_new_private(&self.dir.join(RETIRED_FILE), b"")
            .map_err(io_err("mark the old key store as retired"))
    }

    /// Every record this store has a key file or a shredded marker for, in a fixed order, and
    /// how many other files are in the directory (they are not copied by a rotation).
    pub(super) fn listing(&self) -> Result<(Vec<Held>, usize), KeyStoreError> {
        let mut records: BTreeMap<String, Held> = BTreeMap::new();
        let mut others = 0;
        for item in fs::read_dir(&self.dir).map_err(io_err("list the key store"))? {
            let name = item.map_err(io_err("list the key store"))?.file_name();
            let name = name.to_string_lossy();
            if name == META_FILE {
                continue;
            }
            let Some((id, is_marker)) = parse_file_name(&name) else {
                others += 1;
                continue;
            };
            let held = records.entry(id.to_string()).or_insert(Held {
                id,
                has_key: false,
                has_marker: false,
            });
            if is_marker {
                held.has_marker = true;
            } else {
                held.has_key = true;
            }
        }
        Ok((records.into_values().collect(), others))
    }

    /// Wrap keys that already exist under this store's KEK (a rotation). Refuses to overwrite.
    pub(super) fn adopt(&self, id: &RecordId, keys: &RecordKeys) -> Result<(), KeyStoreError> {
        self.write_keys(id, keys.key(), keys.salt())
    }

    /// Leave a shredded marker for a record this store never held keys for (a rotation).
    pub(super) fn mark_shredded(&self, id: &RecordId) -> Result<(), KeyStoreError> {
        write_new_private(&self.marker_path(id), b"").map_err(io_err("write the shredded marker"))
    }

    /// Remove a store that a failed rotation made, with everything in it. Best effort.
    pub(super) fn discard_store(&self) {
        if let Ok(items) = fs::read_dir(&self.dir) {
            for item in items.flatten() {
                let _ = secure_remove(&item.path());
            }
        }
        let _ = fs::remove_dir(&self.dir);
    }

    fn write_keys(&self, id: &RecordId, key: &DataKey, salt: &Salt) -> Result<(), KeyStoreError> {
        let mut plain = Zeroizing::new(Vec::with_capacity(KEY_LEN + SALT_LEN));
        plain.extend_from_slice(key.expose());
        plain.extend_from_slice(salt.expose());
        let wrapped = seal(&self.wrap_key(id), &wrap_context(id), &plain).map_err(map_crypto)?;
        match write_new_private(&self.key_path(id), &wrapped) {
            Ok(()) => Ok(()),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                Err(KeyStoreError::AlreadyExists)
            }
            Err(source) => Err(KeyStoreError::Io {
                action: "write a key file",
                source,
            }),
        }
    }

    fn key_path(&self, id: &RecordId) -> PathBuf {
        self.dir.join(format!("{}.key", id.file_stem()))
    }

    fn marker_path(&self, id: &RecordId) -> PathBuf {
        self.dir.join(format!("{}.shredded", id.file_stem()))
    }

    fn wrap_key(&self, id: &RecordId) -> DataKey {
        DataKey::derive_from(&self.kek, &wrap_context(id))
    }

    fn meta_key(&self) -> DataKey {
        DataKey::derive_from(&self.kek, META_AAD)
    }
}

/// The HKDF `info` and the associated data for wrapping one record's keys.
fn wrap_context(id: &RecordId) -> Vec<u8> {
    let mut context = WRAP_DOMAIN.to_vec();
    context.extend_from_slice(id.to_string().as_bytes());
    context
}

fn map_crypto(err: CryptoError) -> KeyStoreError {
    match err {
        CryptoError::RandomUnavailable => KeyStoreError::RandomUnavailable,
        _ => KeyStoreError::Damaged,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store() -> (tempfile::TempDir, KeyStore) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keystore");
        let store = KeyStore::create(&path, Kek::generate().unwrap()).unwrap();
        (dir, store)
    }

    #[test]
    fn keys_round_trip() {
        let (_dir, store) = store();
        let case = CaseId::random().unwrap();
        let made = store.new_record_keys(case, 3).unwrap();
        let got = store.get(&RecordId::new(case, 3)).unwrap();
        assert_eq!(made.key().expose(), got.key().expose());
        assert_eq!(made.salt().expose(), got.salt().expose());
    }

    #[test]
    fn every_record_gets_its_own_key_and_salt() {
        let (_dir, store) = store();
        let case = CaseId::random().unwrap();
        let a = store.new_record_keys(case, 1).unwrap();
        let b = store.new_record_keys(case, 2).unwrap();
        assert_ne!(a.key().expose(), b.key().expose());
        assert_ne!(a.salt().expose(), b.salt().expose());
    }

    #[test]
    fn a_record_id_never_gets_keys_twice() {
        let (_dir, store) = store();
        let case = CaseId::random().unwrap();
        let first = store.new_record_keys(case, 1).unwrap();
        assert!(matches!(
            store.new_record_keys(case, 1).err(),
            Some(KeyStoreError::AlreadyExists)
        ));
        // The first keys are untouched by the refused second attempt.
        let got = store.get(&RecordId::new(case, 1)).unwrap();
        assert_eq!(first.key().expose(), got.key().expose());
        // Not even after shredding.
        store.destroy(&RecordId::new(case, 1)).unwrap();
        assert!(matches!(
            store.new_record_keys(case, 1).err(),
            Some(KeyStoreError::AlreadyExists)
        ));
    }

    #[test]
    fn destroy_is_final_and_repeatable() {
        let (dir, store) = store();
        let case = CaseId::random().unwrap();
        let id = RecordId::new(case, 5);
        store.new_record_keys(case, 5).unwrap();
        assert_eq!(store.destroy(&id).unwrap(), Destroyed::Now);
        assert!(matches!(
            store.get(&id).err(),
            Some(KeyStoreError::Shredded)
        ));
        assert_eq!(store.destroy(&id).unwrap(), Destroyed::AlreadyShredded);
        assert!(!dir
            .path()
            .join("keystore")
            .join(format!("{}.key", id.file_stem()))
            .exists());
    }

    #[test]
    fn destroying_an_unknown_record_is_an_error_not_a_marker() {
        let (dir, store) = store();
        let id = RecordId::new(CaseId::random().unwrap(), 1);
        assert!(matches!(
            store.destroy(&id).err(),
            Some(KeyStoreError::NotFound)
        ));
        assert!(matches!(
            store.get(&id).err(),
            Some(KeyStoreError::NotFound)
        ));
        assert!(!dir
            .path()
            .join("keystore")
            .join(format!("{}.shredded", id.file_stem()))
            .exists());
    }

    #[test]
    fn an_interrupted_destroy_is_finished_by_repeating_it() {
        let (dir, store) = store();
        let case = CaseId::random().unwrap();
        let id = RecordId::new(case, 2);
        store.new_record_keys(case, 2).unwrap();
        // The marker was written, then the process died before the key file was removed.
        let marker = dir
            .path()
            .join("keystore")
            .join(format!("{}.shredded", id.file_stem()));
        fs::write(&marker, b"").unwrap();
        assert!(matches!(
            store.get(&id).err(),
            Some(KeyStoreError::Shredded)
        ));
        assert_eq!(store.destroy(&id).unwrap(), Destroyed::Now);
        assert_eq!(store.destroy(&id).unwrap(), Destroyed::AlreadyShredded);
    }

    #[test]
    fn the_wrong_kek_is_caught_when_the_store_is_opened() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("keystore");
        let kek_path = dir.path().join("kek");
        let kek = Kek::create(&kek_path).unwrap();
        KeyStore::create(&path, kek).unwrap();
        assert!(KeyStore::open(&path, Kek::load(&kek_path).unwrap()).is_ok());
        assert!(matches!(
            KeyStore::open(&path, Kek::generate().unwrap()).err(),
            Some(KeyStoreError::WrongKek)
        ));
    }

    #[test]
    fn a_directory_that_is_not_a_store_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            KeyStore::open(dir.path(), Kek::generate().unwrap()).err(),
            Some(KeyStoreError::NotAKeyStore)
        ));
    }

    #[test]
    fn a_modified_key_file_is_detected() {
        let (dir, store) = store();
        let case = CaseId::random().unwrap();
        let id = RecordId::new(case, 1);
        store.new_record_keys(case, 1).unwrap();
        let path = dir
            .path()
            .join("keystore")
            .join(format!("{}.key", id.file_stem()));
        let mut bytes = fs::read(&path).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 1;
        fs::write(&path, &bytes).unwrap();
        assert!(matches!(store.get(&id).err(), Some(KeyStoreError::Damaged)));
    }

    #[test]
    fn a_key_file_copied_to_another_record_does_not_unwrap() {
        let (dir, store) = store();
        let case = CaseId::random().unwrap();
        let (a, b) = (RecordId::new(case, 1), RecordId::new(case, 2));
        store.new_record_keys(case, 1).unwrap();
        store.new_record_keys(case, 2).unwrap();
        let keys = dir.path().join("keystore");
        fs::copy(
            keys.join(format!("{}.key", a.file_stem())),
            keys.join(format!("{}.key", b.file_stem())),
        )
        .unwrap();
        assert!(matches!(store.get(&b).err(), Some(KeyStoreError::Damaged)));
        assert!(store.get(&a).is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn the_store_and_its_files_are_private() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, store) = store();
        let case = CaseId::random().unwrap();
        let id = RecordId::new(case, 1);
        store.new_record_keys(case, 1).unwrap();
        let keys = dir.path().join("keystore");
        let mode = |p: &Path| fs::metadata(p).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&keys), 0o700);
        assert_eq!(mode(&keys.join(META_FILE)), 0o600);
        assert_eq!(mode(&keys.join(format!("{}.key", id.file_stem()))), 0o600);
    }

    #[test]
    fn the_debug_text_of_a_store_has_no_key() {
        let (_dir, store) = store();
        let text = format!("{store:?}");
        assert!(text.contains("KeyStore"));
        assert!(!text.contains("kek"));
    }
}
