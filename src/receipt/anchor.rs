// SPDX-License-Identifier: AGPL-3.0-or-later
//! Anchors: stamped ledger heads, stored next to the ledger (Patch 14, ADR-0010).
//!
//! An anchor says "the ledger had this entry, and the chain up to it, by this time". It is two
//! files in `<ledger>.anchors/`:
//!
//! * the proof exactly as the stamping tool wrote it (`.tsr` or `.ots`), so the standard tools
//!   can check it with no help from Nancy, and
//! * a small JSON record naming the entry (`seq`, `entry_hash`), the method, the hash of the
//!   statement that was stamped ([`super::statement`]) and the hash of the proof file.
//!
//! [`check`] then asks, for each anchor: is the proof intact, does it cover this entry's
//! statement, and **is that entry still in the ledger, with the same hash?** A ledger with
//! entries cut off the end, or one rewritten from some earlier point, fails that last question.
//! This is the one thing the chain alone cannot see (`docs/security/ledger-guarantees.md`).
//!
//! **Limits, stated plainly.**
//! * The check is as fresh as the latest anchor. Entries added after it, and cut off again, are
//!   invisible until the next anchor.
//! * Someone who can rewrite the ledger can also delete the anchor folder, or replace it with
//!   forged records that match the rewritten chain. Two things defeat that: keep a copy of the
//!   anchors somewhere else (`--anchors DIR`), and check the time-stamp signatures against the
//!   authority's certificate (`--ca-file`). OpenTimestamps proofs are checked with `ots verify`,
//!   which needs a Bitcoin node; Nancy does not do it.
//! * Anchors name a position and a hash, not content. They are not secret, but they do tell a
//!   reader how many entries the ledger had (`docs/security/data-protection-design.md`).

use std::fmt;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use super::external::{verify_tsa_token, ExternalError, TsaTrust};
use super::fsutil::{ensure_private_dir, read_limited, write_new_private, write_replacing};
use super::hash::hash_bytes;
use super::statement::Subject;
use super::{inspect_as, Method, Proof, ReceiptError, MAX_PROOF_LEN};
use crate::ledger::canonical::canonical;
use crate::ledger::{Entry, Hex32, Timestamp};

/// `kind` in an anchor record.
pub const RECORD_KIND: &str = "ledger-head-anchor";
const RECORD_VERSION: u64 = 1;
const RECORD_SUFFIX: &str = ".json";
/// An anchor record is a few hundred bytes.
const MAX_RECORD_LEN: usize = 16 * 1024;
const MAX_NAME_LEN: usize = 100;

/// The folder anchors for `ledger` go in: its file name with `.anchors` added.
pub fn anchors_dir_for(ledger: &Path) -> PathBuf {
    let mut name = ledger
        .file_name()
        .map(|name| name.to_os_string())
        .unwrap_or_else(|| "ledger".into());
    name.push(".anchors");
    ledger.with_file_name(name)
}

/// What a stored anchor says about itself. Read from disk, so not trusted until [`check`]ed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Anchor {
    pub subject: Subject,
    pub method: Method,
    pub statement_hash: Hex32,
    pub proof_file: String,
    pub proof_hash: Hex32,
}

impl Anchor {
    fn to_bytes(&self) -> Vec<u8> {
        let value = json!({
            "v": RECORD_VERSION,
            "kind": RECORD_KIND,
            "method": self.method.as_str(),
            "seq": self.subject.seq,
            "entry_hash": self.subject.entry_hash.to_string(),
            "statement_sha256": self.statement_hash.to_string(),
            "proof_file": self.proof_file,
            "proof_sha256": self.proof_hash.to_string(),
        });
        // The values are all strings and small integers, which canonical JSON accepts.
        let mut bytes = canonical(&value).unwrap_or_default();
        bytes.push(b'\n');
        bytes
    }

    fn parse(bytes: &[u8]) -> Result<Anchor, &'static str> {
        let value: Value = serde_json::from_slice(bytes).map_err(|_| "is not valid JSON")?;
        let object = value.as_object().ok_or("is not a JSON object")?;
        const FIELDS: [&str; 8] = [
            "v",
            "kind",
            "method",
            "seq",
            "entry_hash",
            "statement_sha256",
            "proof_file",
            "proof_sha256",
        ];
        if object.len() != FIELDS.len() || FIELDS.iter().any(|f| !object.contains_key(*f)) {
            return Err("does not have exactly the fields of an anchor record");
        }
        if object["v"].as_u64() != Some(RECORD_VERSION) {
            return Err("has an unknown version");
        }
        if object["kind"].as_str() != Some(RECORD_KIND) {
            return Err("is not an anchor record");
        }
        let method = object["method"]
            .as_str()
            .and_then(|text| text.parse::<Method>().ok())
            .ok_or("names a method Nancy does not know")?;
        let seq = object["seq"]
            .as_u64()
            .filter(|&seq| seq < (1u64 << 53))
            .ok_or("has a bad seq")?;
        let hash = |field: &str| -> Result<Hex32, &'static str> {
            object[field]
                .as_str()
                .and_then(|text| text.parse::<Hex32>().ok())
                .ok_or("has a hash that is not 64 lowercase hex characters")
        };
        let proof_file = object["proof_file"]
            .as_str()
            .ok_or("has a bad proof_file")?;
        if !is_safe_proof_name(proof_file, method) {
            return Err("names a proof file outside the anchor folder or of the wrong kind");
        }
        Ok(Anchor {
            subject: Subject {
                seq,
                entry_hash: hash("entry_hash")?,
            },
            method,
            statement_hash: hash("statement_sha256")?,
            proof_file: proof_file.to_string(),
            proof_hash: hash("proof_sha256")?,
        })
    }
}

/// A proof file name is plain: letters, digits, `.`, `-`, `_`, not starting with a dot, and
/// ending in the method's extension. No path separator can get through, so a record cannot point
/// Nancy at a file elsewhere.
fn is_safe_proof_name(name: &str, method: Method) -> bool {
    !name.is_empty()
        && name.len() <= MAX_NAME_LEN
        && !name.starts_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        && name.ends_with(&format!(".{}", method.extension()))
}

/// Why an anchor could not be prepared or stored.
#[derive(Debug)]
pub enum AnchorError {
    Io {
        action: &'static str,
        source: io::Error,
    },
    /// The proof is not a receipt of the method asked for.
    Receipt(ReceiptError),
    /// The proof covers no entry of this ledger.
    NotForThisLedger,
    /// A file of the same name but other content is already stored.
    NameTaken(String),
}

impl fmt::Display for AnchorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AnchorError::Io { action, source } => write!(f, "could not {action}: {source}"),
            AnchorError::Receipt(err) => err.fmt(f),
            AnchorError::NotForThisLedger => write!(
                f,
                "this proof does not cover any entry of this ledger (it may be for another \
                 ledger, or for something other than a statement written by `nancy ledger \
                 anchor`)"
            ),
            AnchorError::NameTaken(name) => {
                write!(
                    f,
                    "{name} is already in the anchor folder with other content"
                )
            }
        }
    }
}

impl std::error::Error for AnchorError {}

fn io_err(action: &'static str) -> impl Fn(io::Error) -> AnchorError {
    move |source| AnchorError::Io { action, source }
}

/// Files written for the first step: the statement to stamp and, for a time-stamp authority, the
/// request to send.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prepared {
    pub statement_path: PathBuf,
    pub statement_hash: Hex32,
    /// `Some` for [`Method::Tsa`] only: the OpenTimestamps client stamps the statement file.
    pub request_path: Option<PathBuf>,
}

/// Write the statement for `subject` (and the request, for [`Method::Tsa`]) into `dir`. Writing
/// the same subject twice gives the same bytes; the files are replaced.
pub fn prepare(dir: &Path, subject: &Subject, method: Method) -> Result<Prepared, AnchorError> {
    ensure_private_dir(dir).map_err(io_err("create the anchor folder"))?;
    let statement_path = dir.join(format!("head-{:010}.statement", subject.seq));
    write_replacing(&statement_path, subject.statement().as_bytes())
        .map_err(io_err("write the statement"))?;
    let statement_hash = subject.statement_hash();
    let request_path = match method {
        Method::Tsa => {
            let path = dir.join(format!("head-{:010}.tsq", subject.seq));
            write_replacing(&path, &super::tsa::build_request(&statement_hash))
                .map_err(io_err("write the request"))?;
            Some(path)
        }
        Method::Ots => None,
    };
    Ok(Prepared {
        statement_path,
        statement_hash,
        request_path,
    })
}

/// The entry of `entries` whose statement hashes to `digest`. A proof carries only the hash, so
/// this is how Nancy learns which entry a proof is for.
pub fn find_subject(entries: &[Entry], digest: &Hex32) -> Option<Subject> {
    entries
        .iter()
        .map(|entry| Subject {
            seq: entry.seq,
            entry_hash: entry.entry_hash,
        })
        .find(|subject| subject.statement_hash() == *digest)
}

/// What [`store`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stored {
    pub anchor: Anchor,
    pub proof: Proof,
    /// The anchor was already stored byte for byte; nothing was written.
    pub already_there: bool,
}

/// Check `proof_bytes` is a `method` receipt covering an entry of `entries`, then store it in
/// `dir` with its record. The proof is checked for shape and for the hash it covers, not for a
/// signature (see [`check`]).
pub fn store(
    dir: &Path,
    entries: &[Entry],
    method: Method,
    proof_bytes: &[u8],
) -> Result<Stored, AnchorError> {
    let proof = inspect_as(method, proof_bytes).map_err(AnchorError::Receipt)?;
    let subject = find_subject(entries, &proof.digest()).ok_or(AnchorError::NotForThisLedger)?;
    let proof_hash = hash_bytes(proof_bytes);
    let stem = format!(
        "{:010}-{}-{}",
        subject.seq,
        method.as_str(),
        &proof_hash.to_string()[..12]
    );
    let anchor = Anchor {
        subject,
        method,
        statement_hash: proof.digest(),
        proof_file: format!("{stem}.{}", method.extension()),
        proof_hash,
    };
    ensure_private_dir(dir).map_err(io_err("create the anchor folder"))?;
    let proof_path = dir.join(&anchor.proof_file);
    let record_path = dir.join(format!("{stem}{RECORD_SUFFIX}"));
    let record = anchor.to_bytes();

    let mut already_there = false;
    match write_new_private(&proof_path, proof_bytes) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            let existing = read_limited(&proof_path, MAX_PROOF_LEN)
                .map_err(io_err("read the stored proof"))?;
            if existing != proof_bytes {
                return Err(AnchorError::NameTaken(anchor.proof_file));
            }
            already_there = fs::read(&record_path).is_ok_and(|existing| existing == record);
        }
        Err(err) => return Err(io_err("store the proof")(err)),
    }
    if !already_there {
        // The record goes second. A crash between the two leaves a proof with no record, which
        // `check` does not look at, and storing again completes it.
        write_replacing(&record_path, &record).map_err(io_err("store the anchor record"))?;
    }
    Ok(Stored {
        anchor,
        proof,
        already_there,
    })
}

// ---------------------------------------------------------------------------------------------
// Checking
// ---------------------------------------------------------------------------------------------

/// What was done about an anchor's signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Signature {
    /// `openssl ts -verify` accepted the token under the trust root given.
    Verified,
    /// No trust root was given, or the method is one Nancy cannot check itself.
    NotChecked,
}

/// What a good anchor says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum State {
    /// A time-stamp token, with the time its authority states.
    Token { stated: Timestamp },
    /// An OpenTimestamps proof that lists a Bitcoin block. Not checked against the chain.
    Bitcoin { heights: Vec<u64> },
    /// An OpenTimestamps proof that a calendar server has promised but not yet committed.
    Pending { calendars: Vec<String> },
}

/// An anchor that passed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Good {
    pub record: String,
    pub subject: Subject,
    pub method: Method,
    pub state: State,
    pub signature: Signature,
}

/// What is wrong with an anchor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Problem {
    /// The record is unreadable or not an anchor record.
    BadRecord(&'static str),
    ProofMissing(String),
    /// The proof file is not the file the record was made for.
    ProofChanged,
    /// The proof cannot be read as a receipt of the recorded method.
    ProofUnreadable(String),
    /// The proof covers a hash other than the statement for the recorded entry.
    ProofNotForEntry,
    /// The ledger ends before the anchored entry: entries have been cut off.
    LedgerTruncated {
        ledger_last: u64,
        anchored: u64,
    },
    /// The ledger has an entry at that position, but not the anchored one: rewritten.
    EntryDiffers {
        seq: u64,
    },
    /// `openssl` said the token is not valid under the trust root.
    SignatureRejected(String),
    /// A trust root was given and `openssl` is not available.
    ToolMissing,
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Problem::BadRecord(why) => write!(f, "the anchor record {why}"),
            Problem::ProofMissing(name) => write!(f, "the proof file {name} is missing"),
            Problem::ProofChanged => write!(f, "the proof file has changed since it was stored"),
            Problem::ProofUnreadable(why) => write!(f, "the proof cannot be read: {why}"),
            Problem::ProofNotForEntry => write!(
                f,
                "the proof does not cover the statement for the entry the record names"
            ),
            Problem::LedgerTruncated {
                ledger_last,
                anchored,
            } => write!(
                f,
                "the ledger ends at seq {ledger_last}, but an anchor covers seq {anchored}: \
                 {} entries have been removed from the end",
                anchored - ledger_last
            ),
            Problem::EntryDiffers { seq } => write!(
                f,
                "the ledger's entry at seq {seq} is not the one that was anchored: the ledger \
                 was rewritten from there or before"
            ),
            Problem::SignatureRejected(why) => write!(f, "{why}"),
            Problem::ToolMissing => write!(f, "{}", ExternalError::NotInstalled),
        }
    }
}

/// A problem with the anchor in `record`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub record: String,
    pub problem: Problem,
}

/// The result of [`check`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub dir: PathBuf,
    /// The anchor folder exists. When it does not, nothing was checked.
    pub folder_found: bool,
    pub good: Vec<Good>,
    pub problems: Vec<Finding>,
}

impl Report {
    pub fn is_ok(&self) -> bool {
        self.problems.is_empty()
    }

    /// The highest `seq` among the anchors that passed. Where several anchors cover that entry
    /// (a pending OpenTimestamps proof and its finished version, or a token and a proof), one
    /// with a time established beats a pending one, then the record's name decides, so the answer
    /// does not depend on the order the folder was listed in.
    pub fn latest_anchored(&self) -> Option<&Good> {
        let strength = |good: &Good| match good.state {
            State::Pending { .. } => 0,
            State::Bitcoin { .. } => 1,
            State::Token { .. } => 2,
        };
        self.good.iter().max_by(|a, b| {
            (a.subject.seq, strength(a), &a.record).cmp(&(b.subject.seq, strength(b), &b.record))
        })
    }

    /// The highest `seq` among the anchors whose time-stamp signature was verified against the
    /// trust root given to [`check`]. `None` if none was: no trust root, or no token.
    pub fn latest_signature_checked(&self) -> Option<u64> {
        self.good
            .iter()
            .filter(|good| good.signature == Signature::Verified)
            .map(|good| good.subject.seq)
            .max()
    }

    /// Anchors that passed whose time evidence is still open: pending OpenTimestamps proofs.
    pub fn pending(&self) -> usize {
        self.good
            .iter()
            .filter(|good| matches!(good.state, State::Pending { .. }))
            .count()
    }

    /// Anchors that passed whose cryptography Nancy did not check itself.
    pub fn unchecked(&self) -> usize {
        self.good
            .iter()
            .filter(|good| good.signature == Signature::NotChecked)
            .count()
    }
}

/// Check every anchor in `dir` against `entries`, which must already have passed the chain
/// verifier (use [`crate::ledger::Ledger::entries`]).
///
/// With `trust`, a time-stamp token's signature is also checked, by `openssl`.
pub fn check(entries: &[Entry], dir: &Path, trust: Option<&TsaTrust>) -> Result<Report, io::Error> {
    let mut report = Report {
        dir: dir.to_path_buf(),
        folder_found: dir.is_dir(),
        good: Vec::new(),
        problems: Vec::new(),
    };
    if !report.folder_found {
        return Ok(report);
    }
    let mut records: Vec<String> = Vec::new();
    for item in fs::read_dir(dir)? {
        let name = item?.file_name().to_string_lossy().into_owned();
        if name.ends_with(RECORD_SUFFIX) && !name.starts_with('.') {
            records.push(name);
        }
    }
    records.sort();
    for record in records {
        match check_one(entries, dir, &record, trust) {
            Ok(good) => report.good.push(good),
            Err(problem) => report.problems.push(Finding { record, problem }),
        }
    }
    Ok(report)
}

fn check_one(
    entries: &[Entry],
    dir: &Path,
    record: &str,
    trust: Option<&TsaTrust>,
) -> Result<Good, Problem> {
    let bytes = read_limited(&dir.join(record), MAX_RECORD_LEN)
        .map_err(|_| Problem::BadRecord("could not be read"))?;
    let anchor = Anchor::parse(&bytes).map_err(Problem::BadRecord)?;

    let proof_path = dir.join(&anchor.proof_file);
    let proof_bytes = match read_limited(&proof_path, MAX_PROOF_LEN) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Err(Problem::ProofMissing(anchor.proof_file));
        }
        Err(_) => {
            return Err(Problem::ProofUnreadable(
                "the file could not be read".into(),
            ))
        }
    };
    if hash_bytes(&proof_bytes) != anchor.proof_hash {
        return Err(Problem::ProofChanged);
    }
    let proof = inspect_as(anchor.method, &proof_bytes)
        .map_err(|err| Problem::ProofUnreadable(err.to_string()))?;
    if anchor.statement_hash != anchor.subject.statement_hash()
        || proof.digest() != anchor.statement_hash
    {
        return Err(Problem::ProofNotForEntry);
    }

    // Is the anchored entry still in the chain?
    let seq = anchor.subject.seq;
    let last = entries.last().map_or(0, |entry| entry.seq);
    if entries.is_empty() || last < seq {
        return Err(Problem::LedgerTruncated {
            ledger_last: last,
            anchored: seq,
        });
    }
    let same = usize::try_from(seq)
        .ok()
        .and_then(|index| entries.get(index))
        .is_some_and(|entry| entry.seq == seq && entry.entry_hash == anchor.subject.entry_hash);
    if !same {
        return Err(Problem::EntryDiffers { seq });
    }

    let mut signature = Signature::NotChecked;
    if let (Some(trust), Proof::Tsa(_)) = (trust, &proof) {
        match verify_tsa_token(trust, &anchor.statement_hash, &proof_path) {
            Ok(()) => signature = Signature::Verified,
            Err(ExternalError::Rejected { reason }) => {
                return Err(Problem::SignatureRejected(format!(
                    "the time-stamp signature is not valid under the certificate given: {reason}"
                )));
            }
            Err(ExternalError::NotInstalled) => return Err(Problem::ToolMissing),
            Err(other) => return Err(Problem::SignatureRejected(other.to_string())),
        }
    }

    let state = match &proof {
        Proof::Tsa(info) => State::Token {
            stated: info.gen_time,
        },
        Proof::Ots(info) if info.is_complete() => State::Bitcoin {
            heights: info.bitcoin_heights.clone(),
        },
        Proof::Ots(info) => State::Pending {
            calendars: info.pending_calendars.clone(),
        },
    };
    Ok(Good {
        record: record.to_string(),
        subject: anchor.subject,
        method: anchor.method,
        state,
        signature,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn subject() -> Subject {
        Subject {
            seq: 3,
            entry_hash: Hex32::from_bytes([9; 32]),
        }
    }

    fn anchor() -> Anchor {
        Anchor {
            subject: subject(),
            method: Method::Tsa,
            statement_hash: subject().statement_hash(),
            proof_file: "0000000003-tsa-0123456789ab.tsr".into(),
            proof_hash: Hex32::from_bytes([5; 32]),
        }
    }

    #[test]
    fn the_folder_is_named_after_the_ledger() {
        assert_eq!(
            anchors_dir_for(Path::new("/x/case.ledger.jsonl")),
            Path::new("/x/case.ledger.jsonl.anchors")
        );
        assert_eq!(anchors_dir_for(Path::new("l")), Path::new("l.anchors"));
    }

    #[test]
    fn a_record_round_trips_and_is_canonical_json_with_a_newline() {
        let bytes = anchor().to_bytes();
        assert!(bytes.ends_with(b"\n"));
        assert_eq!(Anchor::parse(&bytes).unwrap(), anchor());
        // Keys in byte order, no spaces: the canonical form.
        assert!(
            bytes.starts_with(b"{\"entry_hash\":"),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
        assert!(!bytes.contains(&b' '));
    }

    #[test]
    fn a_record_with_a_changed_shape_is_refused() {
        let good = anchor().to_bytes();
        let mut value: Value = serde_json::from_slice(&good).unwrap();
        value["extra"] = json!(1);
        assert!(Anchor::parse(&serde_json::to_vec(&value).unwrap()).is_err());

        for (field, bad) in [
            ("v", json!(2)),
            ("kind", json!("something-else")),
            ("method", json!("pgp")),
            ("seq", json!(-1)),
            ("seq", json!("3")),
            ("entry_hash", json!("ABC")),
            ("statement_sha256", json!(7)),
            ("proof_sha256", json!("0".repeat(63))),
        ] {
            let mut value: Value = serde_json::from_slice(&good).unwrap();
            value[field] = bad;
            assert!(
                Anchor::parse(&serde_json::to_vec(&value).unwrap()).is_err(),
                "{field}"
            );
        }
        assert!(Anchor::parse(b"[]").is_err());
        assert!(Anchor::parse(b"not json").is_err());
        assert!(Anchor::parse(b"").is_err());
    }

    #[test]
    fn a_proof_file_name_cannot_leave_the_folder() {
        for bad in [
            "../x.tsr",
            "a/b.tsr",
            "a\\b.tsr",
            ".hidden.tsr",
            "",
            "x.ots", // wrong extension for a tsa anchor
            "x y.tsr",
            "x.tsr\n",
            "/etc/passwd",
        ] {
            assert!(!is_safe_proof_name(bad, Method::Tsa), "{bad:?}");
        }
        assert!(is_safe_proof_name(
            "0000000003-tsa-0123456789ab.tsr",
            Method::Tsa
        ));
        assert!(!is_safe_proof_name(
            &format!("{}.tsr", "a".repeat(200)),
            Method::Tsa
        ));
    }

    #[test]
    fn problems_read_in_plain_words() {
        let text = Problem::LedgerTruncated {
            ledger_last: 4,
            anchored: 9,
        }
        .to_string();
        assert!(text.contains("ledger ends at seq 4"), "{text}");
        assert!(text.contains("5 entries have been removed"), "{text}");
    }
}
