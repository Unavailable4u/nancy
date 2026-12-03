// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hashing a file without keeping it (Patch 14, red line 2).
//!
//! The file is read in fixed-size pieces and fed to SHA-256 as it goes. Only the 32-byte result
//! and the byte count survive. The file is never held in memory, never copied, never written
//! anywhere, and its name is not recorded by anything in this module.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::ledger::Hex32;

/// How much of a file is read at a time. The memory a hash needs, however large the file.
pub const READ_BUFFER_LEN: usize = 64 * 1024;

/// What is kept of a file: its SHA-256 and its length. Nothing else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FileHash {
    pub hash: Hex32,
    pub len: u64,
}

/// SHA-256 of a reader, read to its end in pieces of [`READ_BUFFER_LEN`] bytes.
pub fn hash_reader<R: Read>(mut reader: R) -> io::Result<FileHash> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; READ_BUFFER_LEN];
    let mut len: u64 = 0;
    loop {
        match reader.read(&mut buffer) {
            Ok(0) => break,
            Ok(count) => {
                hasher.update(&buffer[..count]);
                len += count as u64;
            }
            Err(err) if err.kind() == io::ErrorKind::Interrupted => {}
            Err(err) => return Err(err),
        }
    }
    Ok(FileHash {
        hash: Hex32::from_bytes(hasher.finalize().into()),
        len,
    })
}

/// SHA-256 of the file at `path`, streamed. A directory is refused with a clear error rather than
/// whatever the platform says when asked to read one. The path `-` is standard input.
pub fn hash_file(path: &Path) -> io::Result<FileHash> {
    if path == Path::new("-") {
        return hash_reader(io::stdin().lock());
    }
    let file = File::open(path)?;
    if file.metadata()?.is_dir() {
        return Err(io::Error::other("this is a directory, not a file"));
    }
    hash_reader(file)
}

/// SHA-256 of bytes already in memory (statements, proofs: small things Nancy builds itself).
pub fn hash_bytes(bytes: &[u8]) -> Hex32 {
    Hex32::from_bytes(Sha256::digest(bytes).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    #[test]
    fn known_vectors() {
        assert_eq!(hash_bytes(b"abc").to_string(), ABC);
        assert_eq!(hash_bytes(b"").to_string(), EMPTY);
        let streamed = hash_reader(&b"abc"[..]).unwrap();
        assert_eq!(streamed.hash.to_string(), ABC);
        assert_eq!(streamed.len, 3);
        let empty = hash_reader(&b""[..]).unwrap();
        assert_eq!(empty.hash.to_string(), EMPTY);
        assert_eq!(empty.len, 0);
    }

    /// A reader that hands out one byte per call and fails with `Interrupted` in between, which a
    /// signal can do to a real read. Streaming must give the same answer as hashing at once.
    struct Awkward<'a> {
        data: &'a [u8],
        interrupt_next: bool,
    }

    impl Read for Awkward<'_> {
        fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
            self.interrupt_next = !self.interrupt_next;
            if self.interrupt_next {
                return Err(io::Error::from(io::ErrorKind::Interrupted));
            }
            match self.data.split_first() {
                Some((&byte, rest)) => {
                    buf[0] = byte;
                    self.data = rest;
                    Ok(1)
                }
                None => Ok(0),
            }
        }
    }

    #[test]
    fn interrupted_and_one_byte_reads_give_the_same_hash() {
        let data: Vec<u8> = (0..1000u32).map(|n| (n % 251) as u8).collect();
        let awkward = hash_reader(Awkward {
            data: &data,
            interrupt_next: false,
        })
        .unwrap();
        assert_eq!(awkward.hash, hash_bytes(&data));
        assert_eq!(awkward.len, 1000);
    }

    #[test]
    fn sizes_around_the_buffer_boundary_agree_with_a_single_pass() {
        for len in [
            0,
            1,
            READ_BUFFER_LEN - 1,
            READ_BUFFER_LEN,
            READ_BUFFER_LEN + 1,
            3 * READ_BUFFER_LEN + 7,
        ] {
            let data: Vec<u8> = (0..len).map(|n| (n % 253) as u8).collect();
            let streamed = hash_reader(&data[..]).unwrap();
            assert_eq!(streamed.hash, hash_bytes(&data), "length {len}");
            assert_eq!(streamed.len, len as u64);
        }
    }

    #[test]
    fn a_directory_is_refused_by_name() {
        let dir = tempfile::tempdir().unwrap();
        let err = hash_file(dir.path()).unwrap_err();
        assert!(err.to_string().contains("directory"), "{err}");
    }

    #[test]
    fn a_missing_file_is_an_error_not_an_empty_hash() {
        let dir = tempfile::tempdir().unwrap();
        assert!(hash_file(&dir.path().join("nothing")).is_err());
    }
}
