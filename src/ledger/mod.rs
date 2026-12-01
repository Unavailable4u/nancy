// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tamper-evident case ledger (Patch 06, ADR-0003).
//!
//! An append-only JSON Lines file in which every entry carries the hash of the one before it. It
//! stores commitments and metadata, never content: no names, no free text, no receipts, no
//! evidence. Changing, removing, reordering or duplicating an entry breaks the chain and the
//! verifier says where. Cutting entries off the end does **not** break it; see
//! `docs/security/ledger-guarantees.md`.
//!
//! * [`canonical`]: canonical JSON v1, the bytes every hash is taken over.
//! * [`entry`]: the fixed fields as validated types, and the two hash constructions.
//! * [`store`]: create, append (locked, verified, synced), read the head and the entries.
//! * [`verify`]: the one verifier every command uses.

pub mod canonical;
pub mod entry;
pub mod store;
pub mod verify;

pub use entry::{
    payload_commitment, ActorRole, CaseId, Entry, EntryError, EventType, Hex32, Timestamp,
};
pub use store::{CommitError, Ledger, StoreError};
pub use verify::{verify_bytes, ErrorKind, Head, Report, VerifyError};
