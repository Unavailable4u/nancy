// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ledger file: create, append, read the head.
//!
//! Appending takes an exclusive lock on the file (`File::lock`, Rust 1.89), verifies the whole
//! ledger under that lock, writes one line and calls `sync_all`. Two processes appending at once
//! therefore take turns, and nothing is ever written after a ledger that does not verify.
//!
//! Verifying the whole file on every append costs time in proportion to the ledger's length. A
//! case ledger is thousands of lines at most, so that is milliseconds, and it keeps one code path
//! (the verifier) responsible for deciding what a good ledger is. If ledgers ever grow large, a
//! fast path that checks only the tail can be added without changing the file format.

use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use super::entry::{ActorRole, CaseId, Entry, EntryError, EventType, Hex32, Timestamp};
use super::verify::{verify_bytes, ErrorKind, Head, Report, VerifyError};

/// Why a ledger operation failed.
#[derive(Debug)]
pub enum StoreError {
    /// A file operation failed. `action` says which, in words.
    Io {
        action: &'static str,
        source: io::Error,
    },
    /// The ledger does not verify, so nothing may be appended to it or published from it.
    Invalid(VerifyError),
    /// The system clock is earlier than the last entry. Appending would write a time that goes
    /// backwards, which the verifier rejects, so the append is refused instead.
    ClockBehind { head: Timestamp, now: Timestamp },
    /// The system clock is unusable (before 1970 or after year 9999).
    ClockUnusable,
    /// The operating system could not supply random bytes.
    RandomUnavailable,
    /// The entry itself is not acceptable (for example, the reserved genesis event type).
    Entry(EntryError),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io { action, source } => write!(f, "cannot {action}: {source}"),
            StoreError::Invalid(err) => write!(f, "the ledger does not verify: {err}"),
            StoreError::ClockBehind { head, now } => write!(
                f,
                "the system clock ({now}) is earlier than the last entry ({head}); \
                 fix the clock, nothing was written"
            ),
            StoreError::ClockUnusable => write!(f, "the system clock is not usable"),
            StoreError::RandomUnavailable => {
                write!(f, "the operating system could not supply random bytes")
            }
            StoreError::Entry(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<EntryError> for StoreError {
    fn from(err: EntryError) -> Self {
        StoreError::Entry(err)
    }
}

fn empty_ledger() -> StoreError {
    StoreError::Invalid(VerifyError {
        seq: 0,
        kind: ErrorKind::Empty,
        message: "empty ledger: no genesis entry".into(),
    })
}

fn io_err(action: &'static str) -> impl FnOnce(io::Error) -> StoreError {
    move |source| StoreError::Io { action, source }
}

/// A handle to a ledger file. Holds only the path: every operation opens, locks and closes the
/// file, so a handle never goes stale.
#[derive(Debug, Clone)]
pub struct Ledger {
    path: PathBuf,
}

impl Ledger {
    /// A handle to an existing ledger. Does not touch the file.
    pub fn open(path: impl Into<PathBuf>) -> Ledger {
        Ledger { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Create a new ledger holding only the genesis entry. Fails if the file already exists, so
    /// an existing ledger can never be overwritten by mistake.
    pub fn init(path: impl Into<PathBuf>) -> Result<Ledger, StoreError> {
        Ledger::init_at(
            path,
            Timestamp::now().map_err(|_| StoreError::ClockUnusable)?,
        )
    }

    /// [`Ledger::init`] with the genesis time given, for tests and imports.
    pub fn init_at(path: impl Into<PathBuf>, ts: Timestamp) -> Result<Ledger, StoreError> {
        let ledger = Ledger::open(path);
        let ledger_id = CaseId::random().map_err(|_| StoreError::RandomUnavailable)?;
        let line = Entry::genesis(ts, ledger_id)?.to_line()?;

        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            // Metadata about cases is confidential even though it holds no content.
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&ledger.path)
            .map_err(io_err("create the ledger"))?;
        if let Err(source) = file.write_all(&line).and_then(|()| file.sync_all()) {
            drop(file);
            let _ = std::fs::remove_file(&ledger.path); // so that init can be retried
            return Err(StoreError::Io {
                action: "write the genesis entry",
                source,
            });
        }
        sync_parent_directory(&ledger.path);
        Ok(ledger)
    }

    /// Append one entry stamped with the current time. Returns the entry written.
    ///
    /// The clock is read after the file lock is taken, not before. Reading it first would let a
    /// writer that waited for the lock stamp an entry earlier than the one just written, and its
    /// own append would then be refused as "clock behind".
    pub fn append(
        &self,
        case_id: CaseId,
        event_type: EventType,
        actor_role: ActorRole,
        payload_commitment: Hex32,
    ) -> Result<Entry, StoreError> {
        self.append_inner(None, case_id, event_type, actor_role, payload_commitment)
    }

    /// [`Ledger::append`] with the time given, for tests and imports. The time must not be
    /// earlier than the last entry.
    pub fn append_at(
        &self,
        ts: Timestamp,
        case_id: CaseId,
        event_type: EventType,
        actor_role: ActorRole,
        payload_commitment: Hex32,
    ) -> Result<Entry, StoreError> {
        self.append_inner(
            Some(ts),
            case_id,
            event_type,
            actor_role,
            payload_commitment,
        )
    }

    fn append_inner(
        &self,
        ts: Option<Timestamp>,
        case_id: CaseId,
        event_type: EventType,
        actor_role: ActorRole,
        payload_commitment: Hex32,
    ) -> Result<Entry, StoreError> {
        if event_type == EventType::LedgerInitialised {
            return Err(EntryError::ReservedEvent.into());
        }
        let mut file = OpenOptions::new()
            .read(true)
            .append(true)
            .open(&self.path)
            .map_err(io_err("open the ledger"))?;
        file.lock().map_err(io_err("lock the ledger"))?; // released when `file` is dropped

        let mut raw = Vec::new();
        file.read_to_end(&mut raw)
            .map_err(io_err("read the ledger"))?;
        let report = verify_bytes(&raw);
        if let Some(err) = report.error {
            return Err(StoreError::Invalid(err));
        }
        let head = report.head.ok_or_else(empty_ledger)?;

        // Under the lock, so stamps follow the order of the appends.
        let ts = match ts {
            Some(ts) => ts,
            None => Timestamp::now().map_err(|_| StoreError::ClockUnusable)?,
        };
        if ts < head.ts {
            return Err(StoreError::ClockBehind {
                head: head.ts,
                now: ts,
            });
        }

        let entry = Entry::new(
            head.seq + 1,
            ts,
            case_id,
            event_type,
            actor_role,
            payload_commitment,
            head.entry_hash,
        )?;
        let line = entry.to_line()?;
        let original_len = raw.len() as u64;
        if let Err(source) = file.write_all(&line).and_then(|()| file.sync_all()) {
            // A half-written line would make the whole ledger fail verification. Cut it off.
            let _ = file.set_len(original_len);
            let _ = file.sync_all();
            return Err(StoreError::Io {
                action: "write the entry",
                source,
            });
        }
        Ok(entry)
    }

    /// Walk the whole ledger. A ledger that fails a rule is an `Ok` report with `error` set; an
    /// `Err` means the file could not be read at all.
    pub fn verify(&self) -> Result<Report, StoreError> {
        let raw = self.read_shared()?;
        Ok(verify_bytes(&raw))
    }

    /// The head (last entry) of the ledger, after verifying all of it. A head of a ledger that
    /// does not verify is not worth publishing, so this refuses with [`StoreError::Invalid`].
    pub fn head(&self) -> Result<Head, StoreError> {
        let report = self.verify()?;
        match (report.error, report.head) {
            (Some(err), _) => Err(StoreError::Invalid(err)),
            (None, Some(head)) => Ok(head),
            (None, None) => Err(empty_ledger()),
        }
    }

    /// Read the file under a shared lock, so a read never sees half of an append.
    fn read_shared(&self) -> Result<Vec<u8>, StoreError> {
        let mut file = File::open(&self.path).map_err(io_err("open the ledger"))?;
        match file.lock_shared() {
            Ok(()) => {}
            // Some media (a read-only mount, certain network shares) cannot lock. An auditor
            // must still be able to check a copy from them.
            Err(err) if err.kind() == io::ErrorKind::Unsupported => {}
            Err(err) => {
                return Err(StoreError::Io {
                    action: "lock the ledger",
                    source: err,
                })
            }
        }
        let mut raw = Vec::new();
        file.read_to_end(&mut raw)
            .map_err(io_err("read the ledger"))?;
        Ok(raw)
    }
}

/// Make the new file's directory entry durable. Best effort: not every platform allows it.
fn sync_parent_directory(path: &Path) {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        if let Ok(handle) = File::open(dir) {
            let _ = handle.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}
