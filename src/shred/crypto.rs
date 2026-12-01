// SPDX-License-Identifier: AGPL-3.0-or-later
//! Authenticated encryption: AES-256-GCM from the RustCrypto `aes-gcm` crate (ADR-0004).
//!
//! No cipher is written here. This file only decides the byte layout, picks a fresh random
//! nonce for every encryption, and turns the crate's single opaque failure into one of three
//! errors that say what to look at next.
//!
//! Layout of a sealed value, as stored in the payload store and in a key file:
//!
//! ```text
//! magic "NSL\x01" (4) || nonce (12) || ciphertext (same length as the plaintext) || tag (16)
//! ```
//!
//! The associated data is **not** stored. The reader recomputes it from what it is reading, so a
//! value moved to another record, case or position fails its tag check.

use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload as AeadPayload};
use aes_gcm::Aes256Gcm;
use zeroize::Zeroizing;

use super::secret::DataKey;

/// First four bytes of every sealed value: a format tag and a version.
pub const MAGIC: [u8; 4] = *b"NSL\x01";

/// AES-GCM nonce length in bytes (96 bits).
pub const NONCE_LEN: usize = 12;

/// AES-GCM tag length in bytes (128 bits).
pub const TAG_LEN: usize = 16;

/// Bytes a sealed value adds to its plaintext.
pub const OVERHEAD: usize = MAGIC.len() + NONCE_LEN + TAG_LEN;

/// The longest plaintext [`seal`] accepts, in bytes. Payloads are small structured records (a
/// court order's scope, an attestation's items), never evidence files (red line 2), so a
/// payload this large is a mistake.
pub const MAX_PLAINTEXT_LEN: usize = 1 << 20;

/// Why sealing or opening failed. Messages never contain key, nonce, plaintext or ciphertext
/// bytes (red line 11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CryptoError {
    /// The plaintext is longer than [`MAX_PLAINTEXT_LEN`].
    TooLarge,
    /// The sealed value is too short, or does not start with [`MAGIC`].
    Malformed,
    /// The tag did not verify. Either the key is wrong, or the ciphertext, nonce, tag or
    /// associated data is not what was sealed. AES-GCM does not say which, and neither do we.
    DecryptFailed,
    /// The operating system could not supply a nonce.
    RandomUnavailable,
}

impl std::fmt::Display for CryptoError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CryptoError::TooLarge => write!(
                f,
                "the payload is larger than {MAX_PLAINTEXT_LEN} bytes; Nancy stores small \
                 structured records, not files"
            ),
            CryptoError::Malformed => {
                write!(f, "the sealed data is truncated or not Nancy's format")
            }
            CryptoError::DecryptFailed => write!(
                f,
                "decryption failed: the key is wrong, or the ciphertext, nonce, tag or \
                 associated data was modified"
            ),
            CryptoError::RandomUnavailable => {
                write!(f, "the operating system could not supply random bytes")
            }
        }
    }
}

impl std::error::Error for CryptoError {}

fn cipher(key: &DataKey) -> Result<Aes256Gcm, CryptoError> {
    // A 32-byte slice is always a valid AES-256 key, so this cannot fail.
    Aes256Gcm::new_from_slice(key.expose()).map_err(|_| CryptoError::Malformed)
}

/// Encrypt `plaintext` under `key`, binding it to `aad`. Draws a fresh random nonce from the
/// operating system on every call; never reuse a `(key, nonce)` pair. Nancy uses each data key
/// for exactly one payload, so the nonce could not repeat even in principle.
pub fn seal(key: &DataKey, aad: &[u8], plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if plaintext.len() > MAX_PLAINTEXT_LEN {
        return Err(CryptoError::TooLarge);
    }
    let mut nonce_bytes = [0u8; NONCE_LEN];
    getrandom::fill(&mut nonce_bytes).map_err(|_| CryptoError::RandomUnavailable)?;
    let nonce = Nonce::<Aes256Gcm>::from(nonce_bytes);
    let body = cipher(key)?
        .encrypt(
            &nonce,
            AeadPayload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::DecryptFailed)?;
    let mut sealed = Vec::with_capacity(MAGIC.len() + NONCE_LEN + body.len());
    sealed.extend_from_slice(&MAGIC);
    sealed.extend_from_slice(&nonce_bytes);
    sealed.extend_from_slice(&body);
    Ok(sealed)
}

/// Decrypt a value made by [`seal`], checking its tag against `key` and `aad`. The plaintext
/// comes back in a buffer that wipes itself when dropped.
pub fn open(key: &DataKey, aad: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if sealed.len() < OVERHEAD || sealed[..MAGIC.len()] != MAGIC {
        return Err(CryptoError::Malformed);
    }
    let (nonce_bytes, body) = sealed[MAGIC.len()..].split_at(NONCE_LEN);
    let nonce_array: [u8; NONCE_LEN] =
        nonce_bytes.try_into().map_err(|_| CryptoError::Malformed)?;
    let nonce = Nonce::<Aes256Gcm>::from(nonce_array);
    let plaintext = cipher(key)?
        .decrypt(&nonce, AeadPayload { msg: body, aad })
        .map_err(|_| CryptoError::DecryptFailed)?;
    Ok(Zeroizing::new(plaintext))
}

#[cfg(test)]
mod tests {
    use super::*;

    const AAD: &[u8] = b"associated data";

    #[test]
    fn round_trip() {
        let key = DataKey::generate().unwrap();
        for plaintext in [&b""[..], b"x", b"a synthetic payload", &[7u8; 5000]] {
            let sealed = seal(&key, AAD, plaintext).unwrap();
            assert_eq!(sealed.len(), plaintext.len() + OVERHEAD);
            assert_eq!(&open(&key, AAD, &sealed).unwrap()[..], plaintext);
        }
    }

    #[test]
    fn nonces_are_fresh_for_every_encryption() {
        let key = DataKey::generate().unwrap();
        let a = seal(&key, AAD, b"same plaintext").unwrap();
        let b = seal(&key, AAD, b"same plaintext").unwrap();
        assert_ne!(
            &a[MAGIC.len()..MAGIC.len() + NONCE_LEN],
            &b[MAGIC.len()..MAGIC.len() + NONCE_LEN]
        );
        assert_ne!(a, b);
    }

    #[test]
    fn the_wrong_key_is_rejected() {
        let sealed = seal(&DataKey::generate().unwrap(), AAD, b"payload").unwrap();
        let other = DataKey::generate().unwrap();
        assert_eq!(
            open(&other, AAD, &sealed).err(),
            Some(CryptoError::DecryptFailed)
        );
    }

    #[test]
    fn different_associated_data_is_rejected() {
        let key = DataKey::generate().unwrap();
        let sealed = seal(&key, AAD, b"payload").unwrap();
        assert_eq!(
            open(&key, b"associated datb", &sealed).err(),
            Some(CryptoError::DecryptFailed)
        );
        assert_eq!(
            open(&key, b"", &sealed).err(),
            Some(CryptoError::DecryptFailed)
        );
    }

    #[test]
    fn every_single_bit_flip_is_rejected() {
        let key = DataKey::generate().unwrap();
        let sealed = seal(&key, AAD, b"synthetic payload").unwrap();
        for byte in 0..sealed.len() {
            for bit in 0..8 {
                let mut damaged = sealed.clone();
                damaged[byte] ^= 1 << bit;
                assert!(open(&key, AAD, &damaged).is_err(), "byte {byte} bit {bit}");
            }
        }
    }

    #[test]
    fn truncation_and_extension_are_rejected() {
        let key = DataKey::generate().unwrap();
        let sealed = seal(&key, AAD, b"synthetic payload").unwrap();
        for len in 0..sealed.len() {
            assert!(open(&key, AAD, &sealed[..len]).is_err(), "length {len}");
        }
        let mut longer = sealed.clone();
        longer.push(0);
        assert!(open(&key, AAD, &longer).is_err());
    }

    #[test]
    fn oversized_payloads_are_refused() {
        let key = DataKey::generate().unwrap();
        let big = vec![0u8; MAX_PLAINTEXT_LEN + 1];
        assert_eq!(seal(&key, AAD, &big).err(), Some(CryptoError::TooLarge));
        assert!(seal(&key, AAD, &big[..MAX_PLAINTEXT_LEN]).is_ok());
    }

    #[test]
    fn error_text_holds_no_bytes_from_the_inputs() {
        let key = DataKey::generate().unwrap();
        let sealed = seal(&key, b"SECRET-AAD-MARKER", b"SECRET-PLAINTEXT-MARKER").unwrap();
        let text = open(&DataKey::generate().unwrap(), b"SECRET-AAD-MARKER", &sealed)
            .err()
            .unwrap()
            .to_string();
        assert!(!text.contains("SECRET"));
    }
}
