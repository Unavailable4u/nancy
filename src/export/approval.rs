// SPDX-License-Identifier: AGPL-3.0-or-later
//! A person's approval of one exact record (red line 4: a named human decides).
//!
//! The approval is an `export_approved` ledger entry whose commitment covers the case, the format,
//! the SHA-256 of the record and the approver's role. If the case, the sheet, the mapping or the
//! taxonomy changes the record, the digest changes and the old approval no longer applies.
//!
//! As everywhere in Nancy the role is a label (ADR-0003): this records that someone with write
//! access to the ledger approved, in that role. It does not prove who.

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::ledger::{
    payload_commitment, ActorRole, CaseId, Entry, EventType, Hex32, Ledger, StoreError,
};

/// The `kind` of an approval.
pub const KIND: &str = "export_approval";
/// The only export format there is.
pub const FORMAT: &str = "oecd";

/// The approval file. Everything in it is about a public record; the salt is only there because
/// every ledger commitment has one.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Approval {
    pub kind: String,
    pub v: u64,
    pub case: String,
    pub format: String,
    pub record_sha256: String,
    pub approver_role: String,
    pub ledger_seq: u64,
    pub salt: String,
}

fn commitment(salt: &Hex32, case: &str, record_sha256: &str, role: &str) -> Result<Hex32, String> {
    let payload = json!({
        "kind": KIND,
        "v": 1,
        "case": case,
        "format": FORMAT,
        "record_sha256": record_sha256,
        "approver_role": role,
    });
    payload_commitment(salt.as_bytes(), &payload).map_err(|err| err.to_string())
}

/// Append the approval to the ledger.
pub fn approve(
    ledger: &Ledger,
    case: &str,
    record_sha256: &str,
    role: ActorRole,
) -> Result<Approval, String> {
    if role == ActorRole::System {
        return Err("`system` cannot approve an export: a person in a human role decides".into());
    }
    let mut salt = [0u8; 32];
    getrandom::fill(&mut salt).map_err(|_| "the operating system gave no random bytes")?;
    let salt = Hex32::from_bytes(salt);
    let commit = commitment(&salt, case, record_sha256, role.as_str())?;
    // A public case has no ledger case id, and the entry must not be linkable to an intake
    // record (red line 9), so each approval gets a fresh random one.
    let case_id = CaseId::random().map_err(|_| "the operating system gave no random bytes")?;
    let entry = ledger
        .append(case_id, EventType::ExportApproved, role, commit)
        .map_err(|err: StoreError| err.to_string())?;
    Ok(Approval {
        kind: KIND.into(),
        v: 1,
        case: case.into(),
        format: FORMAT.into(),
        record_sha256: record_sha256.into(),
        approver_role: role.as_str().into(),
        ledger_seq: entry.seq,
        salt: salt.to_string(),
    })
}

/// Is this approval in the ledger, and is it for this record? Returns the ledger entry.
pub fn verify(
    ledger: &Ledger,
    approval: &Approval,
    case: &str,
    record_sha256: &str,
) -> Result<Entry, String> {
    if approval.kind != KIND || approval.v != 1 || approval.format != FORMAT {
        return Err("this is not an OECD export approval of version 1".into());
    }
    if approval.case != case {
        return Err(format!(
            "the approval is for `{}`, not `{case}`",
            approval.case
        ));
    }
    if approval.record_sha256 != record_sha256 {
        return Err(
            "the record has changed since it was approved (case, sheet, mapping or taxonomy): \
             preview it again and approve the new one"
                .into(),
        );
    }
    let salt: Hex32 = approval
        .salt
        .parse()
        .map_err(|_| "the approval's salt is malformed")?;
    let commit = commitment(&salt, case, record_sha256, &approval.approver_role)?;
    ledger
        .entries()
        .map_err(|err| err.to_string())?
        .into_iter()
        .find(|entry| entry.seq == approval.ledger_seq)
        .filter(|entry| {
            entry.event_type == EventType::ExportApproved
                && entry.actor_role.as_str() == approval.approver_role
                && entry.actor_role != ActorRole::System
                && entry.payload_commitment == commit
        })
        .ok_or_else(|| "the ledger holds no entry that backs this approval".into())
}
