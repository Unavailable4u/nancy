// SPDX-License-Identifier: AGPL-3.0-or-later
//! Key material: the per-record key, the per-record salt, and the master key (KEK).
//!
//! Red line 11: none of these types implements `Debug` or `Display`, so a stray `{:?}` or
//! `{}` cannot compile, and none appears in any error message. Each one wipes its bytes when
//! dropped (`ZeroizeOnDrop`). That **reduces** the time key bytes sit in memory; it does not
//! remove the risk. Copies made by the operating system (swap, core dumps), by the CPU
//! (registers, caches) or by code that moved the value before it was dropped are not wiped.
//! `docs/security/shredding-limits.md` says so too.
//!
//! The only way to read the bytes is [`DataKey::expose`], [`Salt::expose`] and
//! [`Kek::expose`]. Search for `expose` in review: each call is a place a secret is used.

use std::io;
use std::path::Path;

use zeroize::{Zeroize, ZeroizeOnDrop, Zeroizing};

use super::fsutil;

/// Length of every key in this module, in bytes (256 bits).
pub const KEY_LEN: usize = 32;

/// Length of the per-record salt, in bytes. Equal to the ledger's `SALT_LEN`.
pub const SALT_LEN: usize = crate::ledger::entry::SALT_LEN;

/// A 256-bit key. Used as the per-record data key `K_r` and, derived from the KEK, as the
/// key that wraps a record's keys.
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct DataKey([u8; KEY_LEN]);

impl DataKey {
    /// A new random key from the operating system's random source.
    pub fn generate() -> Result<DataKey, getrandom::Error> {
        let mut key = DataKey([0u8; KEY_LEN]);
        getrandom::fill(&mut key.0)?;
        Ok(key)
    }

    /// The raw bytes. Only for handing to the cipher.
    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    pub(crate) fn from_bytes(bytes: [u8; KEY_LEN]) -> DataKey {
        DataKey(bytes)
    }

    /// Derive a key from the KEK with HKDF-SHA256 (RFC 5869). `info` names what the key is for
    /// and must differ for every purpose, so that no two purposes ever share a key.
    pub(crate) fn derive_from(kek: &Kek, info: &[u8]) -> DataKey {
        use hkdf::Hkdf;
        use sha2::Sha256;

        let mut key = DataKey([0u8; KEY_LEN]);
        // Expanding to 32 bytes is far below HKDF's limit (255 hash lengths), so this cannot fail.
        let expanded = Hkdf::<Sha256>::new(None, kek.expose()).expand(info, &mut key.0);
        debug_assert!(expanded.is_ok());
        key
    }
}

/// The per-record salt `S_r`: 32 random bytes that go into the record's commitment and nowhere
/// else. Destroying it, along with the key, is what makes the commitment impossible to test
/// guesses against (ADR-0003).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Salt([u8; SALT_LEN]);

impl Salt {
    /// A new random salt from the operating system's random source.
    pub fn generate() -> Result<Salt, getrandom::Error> {
        let mut salt = Salt([0u8; SALT_LEN]);
        getrandom::fill(&mut salt.0)?;
        Ok(salt)
    }

    /// The raw bytes. Only for the commitment.
    pub fn expose(&self) -> &[u8; SALT_LEN] {
        &self.0
    }

    pub(crate) fn from_bytes(bytes: [u8; SALT_LEN]) -> Salt {
        Salt(bytes)
    }
}

/// The master key (key-encryption key) that wraps every record's keys. In v0 it is a 32-byte
/// file with mode 0600 outside the repository and outside every backup of the key store
/// (red lines 15 and 16).
#[derive(Zeroize, ZeroizeOnDrop)]
pub struct Kek([u8; KEY_LEN]);

/// Why a KEK file could not be created or used.
#[derive(Debug)]
pub enum KekError {
    Io {
        action: &'static str,
        source: io::Error,
    },
    /// The file exists. A KEK is never overwritten: that would orphan everything it wraps.
    AlreadyExists,
    /// On Unix the file must not be accessible to group or others.
    PermissionsTooOpen,
    /// Not a regular file of exactly 32 bytes.
    Malformed,
    /// The operating system could not supply random bytes.
    RandomUnavailable,
}

impl std::fmt::Display for KekError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            KekError::Io { action, source } => write!(f, "cannot {action}: {source}"),
            KekError::AlreadyExists => write!(
                f,
                "the KEK file already exists; a KEK is never overwritten, because everything \
                 it wraps would become unreadable"
            ),
            KekError::PermissionsTooOpen => write!(
                f,
                "the KEK file can be read by group or others; run `chmod 600` on it (or make a \
                 new one) before using it"
            ),
            KekError::Malformed => {
                write!(f, "the KEK file is not a regular file of exactly 32 bytes")
            }
            KekError::RandomUnavailable => {
                write!(f, "the operating system could not supply random bytes")
            }
        }
    }
}

impl std::error::Error for KekError {}

fn kek_io(action: &'static str) -> impl FnOnce(io::Error) -> KekError {
    move |source| KekError::Io { action, source }
}

impl Kek {
    /// A new random KEK, not yet saved anywhere.
    pub fn generate() -> Result<Kek, getrandom::Error> {
        let mut kek = Kek([0u8; KEY_LEN]);
        getrandom::fill(&mut kek.0)?;
        Ok(kek)
    }

    /// The raw bytes. Only for key derivation.
    pub fn expose(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Make a new KEK and write it to `path` (mode 0600), refusing to overwrite a file. Keep the
    /// file somewhere that is not backed up together with the key store.
    pub fn create(path: &Path) -> Result<Kek, KekError> {
        let kek = Kek::generate().map_err(|_| KekError::RandomUnavailable)?;
        match fsutil::write_new_private(path, kek.expose()) {
            Ok(()) => Ok(kek),
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => Err(KekError::AlreadyExists),
            Err(err) => Err(KekError::Io {
                action: "write the KEK file",
                source: err,
            }),
        }
    }

    /// Read a KEK file. On Unix, refuses a file that group or others can access.
    pub fn load(path: &Path) -> Result<Kek, KekError> {
        let meta = std::fs::metadata(path).map_err(kek_io("read the KEK file"))?;
        if !meta.is_file() || meta.len() != KEY_LEN as u64 {
            return Err(KekError::Malformed);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if meta.permissions().mode() & 0o077 != 0 {
                return Err(KekError::PermissionsTooOpen);
            }
        }
        let raw = Zeroizing::new(
            fsutil::read_limited(path, KEY_LEN).map_err(kek_io("read the KEK file"))?,
        );
        let bytes: [u8; KEY_LEN] = raw.as_slice().try_into().map_err(|_| KekError::Malformed)?;
        Ok(Kek(bytes))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_random_and_the_right_length() {
        let a = DataKey::generate().unwrap();
        let b = DataKey::generate().unwrap();
        assert_ne!(a.expose(), b.expose());
        assert_eq!(a.expose().len(), 32);
        assert_ne!(
            Salt::generate().unwrap().expose(),
            Salt::generate().unwrap().expose()
        );
    }

    #[test]
    fn derived_keys_depend_on_the_kek_and_the_purpose() {
        let kek = Kek::generate().unwrap();
        let other = Kek::generate().unwrap();
        let a = DataKey::derive_from(&kek, b"purpose a");
        assert_eq!(
            a.expose(),
            DataKey::derive_from(&kek, b"purpose a").expose()
        );
        assert_ne!(
            a.expose(),
            DataKey::derive_from(&kek, b"purpose b").expose()
        );
        assert_ne!(
            a.expose(),
            DataKey::derive_from(&other, b"purpose a").expose()
        );
    }

    #[test]
    fn zeroize_clears_the_bytes() {
        let mut key = DataKey::generate().unwrap();
        assert!(key.expose().iter().any(|&b| b != 0));
        key.zeroize();
        assert!(key.expose().iter().all(|&b| b == 0));
    }

    #[test]
    fn kek_file_round_trip_and_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kek");
        let made = Kek::create(&path).unwrap();
        assert!(matches!(Kek::create(&path), Err(KekError::AlreadyExists)));
        let loaded = Kek::load(&path).unwrap();
        assert_eq!(made.expose(), loaded.expose());
    }

    #[cfg(unix)]
    #[test]
    fn kek_file_must_be_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("kek");
        Kek::create(&path).unwrap();
        for open_mode in [0o640, 0o604, 0o644, 0o660] {
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(open_mode)).unwrap();
            assert!(
                matches!(Kek::load(&path), Err(KekError::PermissionsTooOpen)),
                "mode {open_mode:o} was accepted"
            );
        }
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o400)).unwrap();
        assert!(Kek::load(&path).is_ok());
    }

    #[test]
    fn kek_file_must_be_exactly_32_bytes() {
        let dir = tempfile::tempdir().unwrap();
        for (name, len) in [("short", 31usize), ("long", 33), ("empty", 0)] {
            let path = dir.path().join(name);
            fsutil::write_new_private(&path, &vec![7u8; len]).unwrap();
            assert!(
                matches!(Kek::load(&path), Err(KekError::Malformed)),
                "{name}"
            );
        }
        assert!(matches!(Kek::load(dir.path()), Err(KekError::Malformed)));
    }
}
