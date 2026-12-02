// SPDX-License-Identifier: AGPL-3.0-or-later
//! The operations: add a record, read it back, shred it, and re-shred after a restore.
//!
//! Failure rules, which the tests pin:
//!
//! * **Adding** never leaves a ledger entry without its payload. The keys and the ciphertext are
//!   stored before the entry is written, under the ledger's lock. If anything fails, they are
//!   removed again and nothing is appended. A crash in the instant between storing and
//!   appending can leave an unreferenced key file; it blocks that `(case, seq)` with a clear
//!   error instead of being overwritten (see the limits document).
//! * **Shredding** destroys first and records second. If the process stops in between, the data
//!   is already unreadable and running the same command again appends the missing
//!   `record_shredded` event. The other order could leave a ledger claiming a shred that did
//!   not happen, which is the worse mistake.
//! * **Reading** believes the ledger over the key store: if the ledger says a record was
//!   shredded, a key that is still on disk (a restored backup) is not used.

use std::borrow::Borrow;
use std::convert::Infallible;
use std::fmt;

use serde_json::Value;
use zeroize::Zeroizing;

use super::crypto::{open, seal, MAX_PLAINTEXT_LEN};
use super::keystore::{Destroyed, KeyStore, KeyStoreError};
use super::payloads::{PayloadError, PayloadStore};
use super::{CryptoError, RecordId, ShredError};
use crate::ledger::canonical::canonical;
use crate::ledger::{
    payload_commitment, ActorRole, CaseId, CommitError, Entry, EventType, Hex32, Ledger,
};

const AAD_DOMAIN: &[u8] = b"nancy:payload:v1\n";

/// The associated data that binds a ciphertext to its record: a domain tag, the case id as 36
/// ASCII characters, and `seq` as 8 big-endian bytes. A ciphertext moved to another case or
/// position fails its tag check.
pub fn record_aad(id: &RecordId) -> Vec<u8> {
    let mut aad = AAD_DOMAIN.to_vec();
    aad.extend_from_slice(id.case_id().to_string().as_bytes());
    aad.extend_from_slice(&id.seq().to_be_bytes());
    aad
}

/// A decrypted payload: its canonical JSON bytes, wiped when dropped. Holds content: no `Debug`,
/// no `Display` (red line 11).
pub struct Payload {
    bytes: Zeroizing<Vec<u8>>,
}

impl Payload {
    /// The canonical JSON text of the payload.
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Parse the payload. The returned value is an ordinary one and is **not** wiped when it is
    /// dropped; keep it only as long as it is needed.
    pub fn to_value(&self) -> serde_json::Result<Value> {
        serde_json::from_slice(&self.bytes)
    }
}

/// What [`append_with_payload`] wrote.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Appended {
    pub entry: Entry,
    /// The record id to read or shred it by.
    pub record: RecordId,
}

/// Encrypt `payload`, store it, commit to it and append the ledger entry, in one step.
///
/// The record gets new random `K_r` and `S_r`. `payload` is canonicalised first, so a payload
/// that cannot be (a float, say) fails before anything is written. The ciphertext is bound to
/// `case_id || seq` by the associated data, with `seq` the ledger's own, certain under its lock.
pub fn append_with_payload(
    ledger: &Ledger,
    keystore: &KeyStore,
    payloads: &PayloadStore,
    case_id: CaseId,
    event: EventType,
    role: ActorRole,
    payload: &Value,
) -> Result<Appended, ShredError> {
    append_with_payload_guarded(ledger, keystore, payloads, case_id, event, role, |_| {
        Ok::<&Value, Infallible>(payload)
    })
    .map_err(|err| match err {
        GuardedError::Shred(err) => err,
        GuardedError::Refused(never) => match never {},
    })
}

/// Why [`append_with_payload_guarded`] failed.
#[derive(Debug)]
pub enum GuardedError<G> {
    /// The caller's check refused the step. Nothing was stored and nothing was appended.
    Refused(G),
    /// The step was not refused, but adding the record failed.
    Shred(ShredError),
}

impl<G: fmt::Display> fmt::Display for GuardedError<G> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GuardedError::Refused(err) => err.fmt(f),
            GuardedError::Shred(err) => err.fmt(f),
        }
    }
}

impl<G: fmt::Debug + fmt::Display> std::error::Error for GuardedError<G> {}

/// [`append_with_payload`] where the payload is made, and the step approved, **under the
/// ledger's lock** (Patch 12).
///
/// `prepare` runs after the ledger has been verified, with every entry already in it. It returns
/// the payload to store, or an error that refuses the step. Because the lock is held, the entries
/// `prepare` saw are exactly the ones the new entry follows: a check made there cannot be undone
/// by another writer before the append. Nothing is stored before `prepare` succeeds, so a refusal
/// leaves the ledger, the key store and the payload store as they were.
///
/// `prepare` runs while other writers wait, so keep it quick.
pub fn append_with_payload_guarded<G, V: Borrow<Value>>(
    ledger: &Ledger,
    keystore: &KeyStore,
    payloads: &PayloadStore,
    case_id: CaseId,
    event: EventType,
    role: ActorRole,
    prepare: impl FnOnce(&[Entry]) -> Result<V, G>,
) -> Result<Appended, GuardedError<G>> {
    if event == EventType::RecordShredded {
        return Err(GuardedError::Shred(ShredError::ReservedEvent));
    }

    let mut keys_made: Option<RecordId> = None;
    let mut ciphertext_put: Option<RecordId> = None;
    let outcome = ledger.append_committing_with_history(case_id, event, role, |seq, history| {
        let payload = prepare(history).map_err(GuardedError::Refused)?;
        let payload: &Value = payload.borrow();
        let mut store = || -> Result<Hex32, ShredError> {
            // A payload that cannot be written in canonical form fails here, before anything is
            // stored.
            let plaintext = Zeroizing::new(canonical(payload)?);
            if plaintext.len() > MAX_PLAINTEXT_LEN {
                return Err(CryptoError::TooLarge.into());
            }
            let id = RecordId::new(case_id, seq);
            let keys = keystore.new_record_keys(case_id, seq)?;
            keys_made = Some(id);
            let commitment = payload_commitment(keys.salt().expose(), payload)?;
            let sealed = seal(keys.key(), &record_aad(&id), &plaintext)?;
            payloads.put(&id, &sealed)?;
            ciphertext_put = Some(id);
            Ok(commitment)
        };
        store().map_err(GuardedError::Shred)
    });
    match outcome {
        Ok(entry) => Ok(Appended {
            record: RecordId::new(case_id, entry.seq),
            entry,
        }),
        Err(err) => {
            // Undo only what this call made, so a pre-existing file is never removed.
            if let Some(id) = ciphertext_put {
                let _ = payloads.delete(&id);
            }
            if let Some(id) = keys_made {
                let _ = keystore.discard_unused(&id);
            }
            Err(match err {
                CommitError::Store(err) => GuardedError::Shred(ShredError::Ledger(err)),
                CommitError::Commit(err) => err,
            })
        }
    }
}

/// Decrypt a record and check that its commitment is the one in the ledger.
///
/// Fails with [`ShredError::Shredded`] if the ledger says the record was shredded, or the key
/// store has destroyed its keys. Fails with [`ShredError::Crypto`] if the key is wrong or the
/// ciphertext, nonce, tag or associated data was modified, and with
/// [`ShredError::CommitmentMismatch`] if everything decrypts but is not what was committed.
pub fn read_payload(
    ledger: &Ledger,
    keystore: &KeyStore,
    payloads: &PayloadStore,
    id: &RecordId,
) -> Result<Payload, ShredError> {
    let entries = ledger.entries()?;
    read_payload_from(&entries, keystore, payloads, id)
}

/// [`read_payload`] for a caller that already holds the verified entries (Patch 13).
///
/// `read_payload` takes a shared lock on the ledger file. A caller that is already inside
/// [`append_with_payload_guarded`], which holds the exclusive lock, must not call it: the second
/// lock would wait for the first and never get it. That caller has the verified entries (the
/// history its closure is given) and passes them here instead. `entries` must come from a ledger
/// that verified; nothing here re-checks the chain.
pub fn read_payload_from(
    entries: &[Entry],
    keystore: &KeyStore,
    payloads: &PayloadStore,
    id: &RecordId,
) -> Result<Payload, ShredError> {
    let entry = payload_entry(entries, id)?;
    if shred_event_for(entries, entry).is_some() {
        return Err(ShredError::Shredded(*id));
    }
    let keys = match keystore.get(id) {
        Ok(keys) => keys,
        Err(KeyStoreError::Shredded) => return Err(ShredError::Shredded(*id)),
        Err(KeyStoreError::NotFound) => return Err(ShredError::NoKeys(*id)),
        Err(err) => return Err(err.into()),
    };
    let sealed = payloads.get(id)?;
    let plaintext = open(keys.key(), &record_aad(id), &sealed)?;
    let value: Value = serde_json::from_slice(&plaintext).map_err(|_| ShredError::NotJson(*id))?;
    let commitment = payload_commitment(keys.salt().expose(), &value)?;
    if commitment != entry.payload_commitment {
        return Err(ShredError::CommitmentMismatch(*id));
    }
    Ok(Payload { bytes: plaintext })
}

/// What [`shred_record`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shredded {
    pub record: RecordId,
    /// This call removed the key or the ciphertext. `false` means both were already gone.
    pub destroyed_now: bool,
    /// The `record_shredded` entry this call appended. `None` if the ledger already had one.
    pub ledger_entry: Option<Entry>,
    /// The `seq` of the `record_shredded` entry, new or earlier.
    pub recorded_at_seq: u64,
}

impl Shredded {
    /// `false` when the record had already been shredded and recorded: the repeat changed
    /// nothing.
    pub fn changed_anything(&self) -> bool {
        self.destroyed_now || self.ledger_entry.is_some()
    }
}

/// Destroy a record's key, salt and ciphertext, then append a `record_shredded` event carrying
/// the record's commitment. Safe to repeat: a second call changes nothing and says so, and a
/// call after an interrupted one finishes the job.
///
/// This is crypto-shredding, not a legal deletion (open question 7), and it cannot reach
/// copies outside Nancy. See `docs/security/shredding-limits.md`.
pub fn shred_record(
    ledger: &Ledger,
    keystore: &KeyStore,
    payloads: &PayloadStore,
    id: &RecordId,
    role: ActorRole,
) -> Result<Shredded, ShredError> {
    let entries = ledger.entries()?;
    let entry = payload_entry(&entries, id)?;
    let recorded = shred_event_for(&entries, entry).map(|event| event.seq);

    let key_destroyed = match keystore.destroy(id) {
        Ok(Destroyed::Now) => true,
        Ok(Destroyed::AlreadyShredded) => false,
        // Recorded as shredded and this store has nothing left: the job was done, perhaps from
        // a restored copy of the store that predates the record.
        Err(KeyStoreError::NotFound) if recorded.is_some() => false,
        Err(KeyStoreError::NotFound) => return Err(ShredError::NoKeys(*id)),
        Err(err) => return Err(err.into()),
    };
    let ciphertext_deleted = payloads.delete(id)?;

    let (ledger_entry, recorded_at_seq) = match recorded {
        Some(seq) => (None, seq),
        None => {
            let event = ledger.append(
                entry.case_id,
                EventType::RecordShredded,
                role,
                entry.payload_commitment,
            )?;
            let seq = event.seq;
            (Some(event), seq)
        }
    };
    Ok(Shredded {
        record: *id,
        destroyed_now: key_destroyed || ciphertext_deleted,
        ledger_entry,
        recorded_at_seq,
    })
}

/// What [`replay_shredded`] found and did.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplayReport {
    /// `record_shredded` events in the ledger.
    pub shred_events: usize,
    /// Keys that were still present (a restored backup) and are destroyed now.
    pub keys_destroyed: usize,
    /// Ciphertexts that were still present and are deleted now.
    pub ciphertexts_deleted: usize,
}

/// After restoring a key store or payload store from a backup, destroy again everything the
/// ledger says was shredded. A backup must never bring back what the ledger says is gone
/// (`docs/security/data-protection-design.md`, section 5).
///
/// Run it on every restore, before anything reads the stores. Records the restored stores never
/// held are skipped.
pub fn replay_shredded(
    ledger: &Ledger,
    keystore: &KeyStore,
    payloads: &PayloadStore,
) -> Result<ReplayReport, ShredError> {
    let entries = ledger.entries()?;
    let mut report = ReplayReport::default();
    for event in entries
        .iter()
        .filter(|entry| entry.event_type == EventType::RecordShredded)
    {
        report.shred_events += 1;
        // The shredded record is the earlier entry of the same case with the same commitment.
        let targets = entries
            .iter()
            .take_while(|entry| entry.seq < event.seq)
            .filter(|entry| {
                entry.case_id == event.case_id
                    && entry.payload_commitment == event.payload_commitment
                    && !matches!(
                        entry.event_type,
                        EventType::LedgerInitialised | EventType::RecordShredded
                    )
            });
        for target in targets {
            let id = RecordId::new(target.case_id, target.seq);
            match keystore.destroy(&id) {
                Ok(Destroyed::Now) => report.keys_destroyed += 1,
                Ok(Destroyed::AlreadyShredded) | Err(KeyStoreError::NotFound) => {}
                Err(err) => return Err(err.into()),
            }
            match payloads.delete(&id) {
                Ok(true) => report.ciphertexts_deleted += 1,
                Ok(false) | Err(PayloadError::NotFound) => {}
                Err(err) => return Err(err.into()),
            }
        }
    }
    Ok(report)
}

/// Whether the ledger says `entry`'s record was shredded: a later `record_shredded` event of the
/// same case carries the same commitment.
pub fn is_shredded(entries: &[Entry], entry: &Entry) -> bool {
    shred_event_for(entries, entry).is_some()
}

/// The ledger entry a record id names, if it is one that can carry a payload.
fn payload_entry<'a>(entries: &'a [Entry], id: &RecordId) -> Result<&'a Entry, ShredError> {
    let entry = usize::try_from(id.seq())
        .ok()
        .and_then(|index| entries.get(index))
        .filter(|entry| entry.seq == id.seq() && entry.case_id == id.case_id())
        .ok_or(ShredError::NoSuchEntry(*id))?;
    match entry.event_type {
        EventType::LedgerInitialised | EventType::RecordShredded => {
            Err(ShredError::NotAPayloadEntry(*id))
        }
        _ => Ok(entry),
    }
}

/// The `record_shredded` event for `entry`'s record, if the ledger has one.
fn shred_event_for<'a>(entries: &'a [Entry], entry: &Entry) -> Option<&'a Entry> {
    entries
        .iter()
        .skip_while(|later| later.seq <= entry.seq)
        .find(|later| {
            later.event_type == EventType::RecordShredded
                && later.case_id == entry.case_id
                && later.payload_commitment == entry.payload_commitment
        })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::shred::secret::Kek;

    struct Rig {
        _dir: tempfile::TempDir,
        ledger: Ledger,
        keys: KeyStore,
        payloads: PayloadStore,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::init(dir.path().join("t.ledger.jsonl")).unwrap();
        let keys = KeyStore::create(dir.path().join("keys"), Kek::generate().unwrap()).unwrap();
        let payloads = PayloadStore::create(dir.path().join("payloads")).unwrap();
        Rig {
            _dir: dir,
            ledger,
            keys,
            payloads,
        }
    }

    fn add(rig: &Rig, case: CaseId, n: i64) -> Appended {
        append_with_payload(
            &rig.ledger,
            &rig.keys,
            &rig.payloads,
            case,
            EventType::Promoted,
            ActorRole::Custodian,
            &json!({"synthetic": true, "n": n}),
        )
        .unwrap()
    }

    #[test]
    fn add_then_read_returns_the_payload() {
        let rig = rig();
        let case = CaseId::random().unwrap();
        let added = add(&rig, case, 7);
        assert_eq!(added.entry.seq, 1);
        assert_eq!(added.record, RecordId::new(case, 1));
        let payload = read_payload(&rig.ledger, &rig.keys, &rig.payloads, &added.record).unwrap();
        assert_eq!(
            payload.to_value().unwrap(),
            json!({"synthetic": true, "n": 7})
        );
        assert_eq!(payload.as_bytes(), br#"{"n":7,"synthetic":true}"#);
    }

    #[test]
    fn the_ledger_holds_only_the_commitment() {
        let rig = rig();
        let added = add(&rig, CaseId::random().unwrap(), 7);
        let on_disk = std::fs::read_to_string(rig.ledger.path()).unwrap();
        assert!(!on_disk.contains("synthetic"));
        assert!(on_disk.contains(&added.entry.payload_commitment.to_string()));
    }

    #[test]
    fn a_payload_that_cannot_be_canonical_writes_nothing() {
        let rig = rig();
        let before = std::fs::read(rig.ledger.path()).unwrap();
        let float: Value = serde_json::from_str(r#"{"score": 0.5}"#).unwrap();
        let err = append_with_payload(
            &rig.ledger,
            &rig.keys,
            &rig.payloads,
            CaseId::random().unwrap(),
            EventType::Promoted,
            ActorRole::Custodian,
            &float,
        )
        .err()
        .unwrap();
        assert!(matches!(err, ShredError::Canon(_)));
        assert_eq!(std::fs::read(rig.ledger.path()).unwrap(), before);
        assert_eq!(std::fs::read_dir(rig.payloads.path()).unwrap().count(), 1); // the marker
    }

    #[test]
    fn a_failed_append_removes_what_it_stored() {
        let rig = rig();
        let case = CaseId::random().unwrap();
        // Make the ledger refuse the write: a ledger that does not verify.
        std::fs::write(rig.ledger.path(), b"not a ledger\n").unwrap();
        let err = append_with_payload(
            &rig.ledger,
            &rig.keys,
            &rig.payloads,
            case,
            EventType::Promoted,
            ActorRole::Custodian,
            &json!({"n": 1}),
        )
        .err()
        .unwrap();
        assert!(matches!(err, ShredError::Ledger(_)));
        assert_eq!(std::fs::read_dir(rig.payloads.path()).unwrap().count(), 1);
        assert_eq!(std::fs::read_dir(rig.keys.path()).unwrap().count(), 1);
    }

    #[test]
    fn record_shredded_cannot_be_added_as_a_payload_event() {
        let rig = rig();
        let err = append_with_payload(
            &rig.ledger,
            &rig.keys,
            &rig.payloads,
            CaseId::random().unwrap(),
            EventType::RecordShredded,
            ActorRole::Custodian,
            &json!({}),
        )
        .err()
        .unwrap();
        assert!(matches!(err, ShredError::ReservedEvent));
    }

    #[test]
    fn aad_binds_case_and_position() {
        let case = CaseId::random().unwrap();
        let a = record_aad(&RecordId::new(case, 1));
        assert_ne!(a, record_aad(&RecordId::new(case, 2)));
        assert_ne!(a, record_aad(&RecordId::new(CaseId::random().unwrap(), 1)));
        assert!(a.starts_with(AAD_DOMAIN));
        assert_eq!(a.len(), AAD_DOMAIN.len() + 36 + 8);
    }
}
