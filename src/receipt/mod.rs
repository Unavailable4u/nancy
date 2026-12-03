// SPDX-License-Identifier: AGPL-3.0-or-later
//! Evidence receipts and ledger anchoring (Patch 14, ADR-0010).
//!
//! A *receipt* lets a person show that a file existed by a time without giving the file to anyone:
//! the file is hashed on their machine (SHA-256, streamed, nothing kept but the hash), and only
//! the hash is stamped by an outside party. An *anchor* is the same thing for a ledger head: it
//! stamps a short statement naming the head, so that entries cut off the end of the ledger, or a
//! ledger rewritten from the start, show up against a time nobody on the ledger's host controls.
//!
//! Two stamping routes, both in the standard formats of their own tools, so a receipt can be
//! checked without Nancy at all:
//!
//! * RFC 3161, a time-stamp authority: a `.tsr` file. See [`tsa`].
//! * OpenTimestamps, calendar servers and Bitcoin: an `.ots` file. See [`ots`].
//!
//! * [`hash`]: stream a file into SHA-256 and keep only the result (red line 2).
//! * [`tsa`], [`ots`], [`der`]: read the two proof formats far enough to say which hash they
//!   cover and what they state. They do not check signatures or the Bitcoin chain.
//! * [`external`]: run `openssl ts -verify`, which does check a time-stamp token's signature.
//! * [`statement`]: the three-line text whose hash is stamped for a ledger head.
//! * [`commands`]: what the `nancy receipt` and `nancy ledger anchor` commands do.
//! * [`anchor`]: store anchors next to a ledger, and check that every anchored entry is still in
//!   the chain.
//!
//! **There is no network code here** (red lines 12 and 13; `cargo deny` bans the HTTP crates).
//! Nancy writes the request and reads the answer; a person sends the request with `curl` or
//! `ots`, to an authority they chose.
//!
//! **What a receipt does not show.** That the content is true, who made the file, or that it was
//! not copied from somewhere else. Only that these bytes existed by the stated time, as far as
//! the authority or the Bitcoin chain can be trusted.

pub mod anchor;
pub mod commands;
pub mod der;
pub mod external;
mod fsutil;
pub mod hash;
pub mod ots;
pub mod statement;
pub mod tsa;

use std::fmt;
use std::path::Path;
use std::str::FromStr;

use crate::ledger::Hex32;

pub use fsutil::{read_limited, write_new_private};
pub use hash::{hash_file, hash_reader, FileHash};
pub use ots::{OtsError, OtsInfo};
pub use tsa::{TsaError, TsaInfo};

/// The most a proof or response file may weigh. They are a few kilobytes; this stops a mistaken
/// path from being read into memory.
pub const MAX_PROOF_LEN: usize = 1 << 20;

/// How a hash was stamped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Method {
    /// An RFC 3161 time-stamp authority.
    Tsa,
    /// OpenTimestamps.
    Ots,
}

impl Method {
    pub const ALL: [Method; 2] = [Method::Tsa, Method::Ots];

    pub fn as_str(self) -> &'static str {
        match self {
            Method::Tsa => "tsa",
            Method::Ots => "ots",
        }
    }

    /// The file extension the tool of that method uses.
    pub fn extension(self) -> &'static str {
        match self {
            Method::Tsa => "tsr",
            Method::Ots => "ots",
        }
    }

    pub fn describe(self) -> &'static str {
        match self {
            Method::Tsa => "RFC 3161 time-stamp token",
            Method::Ots => "OpenTimestamps proof",
        }
    }
}

impl fmt::Display for Method {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Method {
    type Err = ();

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Method::ALL
            .into_iter()
            .find(|method| method.as_str() == text)
            .ok_or(())
    }
}

/// A receipt, read: what it covers and what it says. Nothing here has been checked against an
/// authority's signature or the Bitcoin chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Proof {
    Tsa(TsaInfo),
    Ots(OtsInfo),
}

impl Proof {
    pub fn method(&self) -> Method {
        match self {
            Proof::Tsa(_) => Method::Tsa,
            Proof::Ots(_) => Method::Ots,
        }
    }

    /// The SHA-256 value the receipt covers.
    pub fn digest(&self) -> Hex32 {
        match self {
            Proof::Tsa(info) => info.digest,
            Proof::Ots(info) => info.digest,
        }
    }
}

/// Why a file is not a receipt Nancy can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReceiptError {
    /// Neither an OpenTimestamps proof nor a time-stamp response.
    Unrecognised,
    Tsa(TsaError),
    Ots(OtsError),
    /// A receipt of one method where the other was asked for.
    WrongMethod {
        expected: Method,
        found: Method,
    },
}

impl fmt::Display for ReceiptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ReceiptError::Unrecognised => write!(
                f,
                "this is neither an OpenTimestamps proof (.ots) nor an RFC 3161 time-stamp \
                 response (.tsr); a request (.tsq) is not a receipt until an authority answers it"
            ),
            ReceiptError::Tsa(err) => err.fmt(f),
            ReceiptError::Ots(err) => err.fmt(f),
            ReceiptError::WrongMethod { expected, found } => write!(
                f,
                "this is a {}, but a {} was asked for (--method {expected})",
                found.describe(),
                expected.describe()
            ),
        }
    }
}

impl std::error::Error for ReceiptError {}

/// Read a receipt, deciding its kind from its bytes.
pub fn inspect(bytes: &[u8]) -> Result<Proof, ReceiptError> {
    if bytes.starts_with(&ots::MAGIC) {
        ots::inspect_proof(bytes)
            .map(Proof::Ots)
            .map_err(ReceiptError::Ots)
    } else if bytes.first() == Some(&der::SEQUENCE) {
        tsa::inspect_response(bytes)
            .map(Proof::Tsa)
            .map_err(ReceiptError::Tsa)
    } else {
        Err(ReceiptError::Unrecognised)
    }
}

/// [`inspect`], and the receipt must be of `method`.
pub fn inspect_as(method: Method, bytes: &[u8]) -> Result<Proof, ReceiptError> {
    let proof = inspect(bytes)?;
    if proof.method() == method {
        Ok(proof)
    } else {
        Err(ReceiptError::WrongMethod {
            expected: method,
            found: proof.method(),
        })
    }
}

/// Read a receipt file, refusing one larger than [`MAX_PROOF_LEN`].
pub fn read_proof_file(path: &Path) -> std::io::Result<Vec<u8>> {
    read_limited(path, MAX_PROOF_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn methods_parse_and_print_the_same_words() {
        for method in Method::ALL {
            assert_eq!(method.as_str().parse::<Method>(), Ok(method));
            assert_eq!(method.to_string(), method.as_str());
        }
        assert!("sha256".parse::<Method>().is_err());
        assert!("TSA".parse::<Method>().is_err());
    }

    #[test]
    fn unrecognised_bytes_are_named_as_such() {
        assert_eq!(inspect(b""), Err(ReceiptError::Unrecognised));
        assert_eq!(inspect(b"hello"), Err(ReceiptError::Unrecognised));
        // A request is not a receipt, even though it is DER.
        let request = tsa::build_request(&Hex32::from_bytes([3; 32]));
        assert!(matches!(inspect(&request), Err(ReceiptError::Tsa(_))));
    }
}
