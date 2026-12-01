// SPDX-License-Identifier: AGPL-3.0-or-later
//! Crypto-shredding through the public library API: the cases Patch 07 lists, plus the failure
//! and restore paths. Everything here is synthetic. Key bytes come from the code under test.

use std::fs;
use std::path::PathBuf;

use nancy::ledger::{ActorRole, CaseId, EventType, Ledger};
use nancy::shred::crypto::seal;
use nancy::shred::{
    append_with_payload, read_payload, record_aad, replay_shredded, shred_record, DataKey, Kek,
    KeyStore, PayloadStore, RecordId, ShredError,
};
use serde_json::{json, Value};

struct Rig {
    dir: tempfile::TempDir,
    ledger: Ledger,
    keys: KeyStore,
    payloads: PayloadStore,
    case: CaseId,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::init(dir.path().join("t.ledger.jsonl")).unwrap();
        let keys = KeyStore::create(dir.path().join("keys"), Kek::generate().unwrap()).unwrap();
        let payloads = PayloadStore::create(dir.path().join("payloads")).unwrap();
        Rig {
            dir,
            ledger,
            keys,
            payloads,
            case: CaseId::random().unwrap(),
        }
    }

    fn add(&self, n: i64) -> RecordId {
        append_with_payload(
            &self.ledger,
            &self.keys,
            &self.payloads,
            self.case,
            EventType::Promoted,
            ActorRole::Custodian,
            &json!({"synthetic": true, "n": n}),
        )
        .unwrap()
        .record
    }

    fn read(&self, id: &RecordId) -> Result<Value, ShredError> {
        read_payload(&self.ledger, &self.keys, &self.payloads, id).map(|p| p.to_value().unwrap())
    }

    fn shred(&self, id: &RecordId) -> nancy::shred::Shredded {
        shred_record(
            &self.ledger,
            &self.keys,
            &self.payloads,
            id,
            ActorRole::Custodian,
        )
        .unwrap()
    }

    fn ciphertext_path(&self, id: &RecordId) -> PathBuf {
        self.payloads
            .path()
            .join(format!("{}.{}.enc", id.case_id(), id.seq()))
    }

    fn ledger_verifies(&self) -> bool {
        self.ledger.verify().unwrap().is_ok()
    }
}

#[test]
fn round_trip() {
    let rig = Rig::new();
    let id = rig.add(1);
    assert_eq!(rig.read(&id).unwrap(), json!({"synthetic": true, "n": 1}));
    assert!(rig.ledger_verifies());
}

#[test]
fn shred_then_read_fails_clearly_and_the_ledger_still_verifies() {
    let rig = Rig::new();
    let ids: Vec<_> = (1..=5).map(|n| rig.add(n)).collect();
    let before = rig.ledger.entries().unwrap().len();

    let done = rig.shred(&ids[2]);
    assert!(done.destroyed_now);
    assert!(done.ledger_entry.is_some());

    assert!(rig.ledger_verifies());
    assert_eq!(rig.ledger.entries().unwrap().len(), before + 1);
    let err = rig.read(&ids[2]).err().unwrap();
    assert!(matches!(err, ShredError::Shredded(_)));
    assert!(err.to_string().contains("was shredded"), "{err}");
    // Key, salt and ciphertext are gone from disk.
    assert!(!rig.ciphertext_path(&ids[2]).exists());
    assert!(rig.keys.get(&ids[2]).is_err());
}

#[test]
fn other_records_are_unaffected() {
    let rig = Rig::new();
    let ids: Vec<_> = (1..=5).map(|n| rig.add(n)).collect();
    rig.shred(&ids[2]);
    for (index, id) in ids.iter().enumerate().filter(|(index, _)| *index != 2) {
        let n = i64::try_from(index + 1).unwrap();
        assert_eq!(rig.read(id).unwrap(), json!({"synthetic": true, "n": n}));
    }
}

#[test]
fn the_shred_event_carries_the_records_commitment() {
    let rig = Rig::new();
    let id = rig.add(1);
    let done = rig.shred(&id);
    let entries = rig.ledger.entries().unwrap();
    let original = &entries[1];
    let event = done.ledger_entry.unwrap();
    assert_eq!(event.event_type, EventType::RecordShredded);
    assert_eq!(event.payload_commitment, original.payload_commitment);
    assert_eq!(event.case_id, original.case_id);
}

#[test]
fn shredding_twice_is_idempotent_and_says_so() {
    let rig = Rig::new();
    let id = rig.add(1);
    let first = rig.shred(&id);
    let entries_after_first = rig.ledger.entries().unwrap().len();
    let second = rig.shred(&id);
    assert!(!second.changed_anything());
    assert!(second.ledger_entry.is_none());
    assert_eq!(second.recorded_at_seq, first.recorded_at_seq);
    assert_eq!(rig.ledger.entries().unwrap().len(), entries_after_first);
    assert!(rig.ledger_verifies());
}

#[test]
fn an_interrupted_shred_is_finished_by_running_it_again() {
    let rig = Rig::new();
    let id = rig.add(1);
    // The process died after destroying the data and before appending record_shredded.
    rig.keys.destroy(&id).unwrap();
    rig.payloads.delete(&id).unwrap();
    let before = rig.ledger.entries().unwrap().len();
    assert!(matches!(
        rig.read(&id).err().unwrap(),
        ShredError::Shredded(_)
    ));

    let done = rig.shred(&id);
    assert!(
        done.ledger_entry.is_some(),
        "the missing event was not appended"
    );
    assert!(!done.destroyed_now);
    assert_eq!(rig.ledger.entries().unwrap().len(), before + 1);
    assert!(!rig.shred(&id).changed_anything());
}

#[test]
fn a_tampered_ciphertext_is_rejected() {
    let rig = Rig::new();
    let id = rig.add(1);
    let path = rig.ciphertext_path(&id);
    let original = fs::read(&path).unwrap();
    // The magic bytes, the nonce, the body and the tag: any change must be caught.
    for position in [0, 4, 15, 16, original.len() / 2, original.len() - 1] {
        let mut damaged = original.clone();
        damaged[position] ^= 0x01;
        fs::write(&path, &damaged).unwrap();
        assert!(rig.read(&id).is_err(), "byte {position} was not caught");
    }
    fs::write(&path, &original).unwrap();
    assert!(rig.read(&id).is_ok());
}

#[test]
fn a_truncated_ciphertext_is_rejected() {
    let rig = Rig::new();
    let id = rig.add(1);
    let path = rig.ciphertext_path(&id);
    let original = fs::read(&path).unwrap();
    fs::write(&path, &original[..original.len() - 1]).unwrap();
    assert!(rig.read(&id).is_err());
}

#[test]
fn a_ciphertext_under_the_wrong_key_is_rejected() {
    let rig = Rig::new();
    let id = rig.add(1);
    let stranger = DataKey::generate().unwrap();
    let forged = seal(&stranger, &record_aad(&id), br#"{"n":1,"synthetic":true}"#).unwrap();
    fs::write(rig.ciphertext_path(&id), forged).unwrap();
    let err = rig.read(&id).err().unwrap();
    assert!(matches!(err, ShredError::Crypto(_)), "{err}");
}

#[test]
fn a_ciphertext_bound_to_another_position_is_rejected() {
    let rig = Rig::new();
    let first = rig.add(1);
    let second = rig.add(2);
    // Sealed with the second record's own key, but bound to the first record's position.
    let keys = rig.keys.get(&second).unwrap();
    let wrong_aad = seal(
        keys.key(),
        &record_aad(&first),
        br#"{"n":2,"synthetic":true}"#,
    )
    .unwrap();
    fs::write(rig.ciphertext_path(&second), wrong_aad).unwrap();
    let err = rig.read(&second).err().unwrap();
    assert!(matches!(err, ShredError::Crypto(_)), "{err}");
}

#[test]
fn a_ciphertext_moved_from_another_record_is_rejected() {
    let rig = Rig::new();
    let first = rig.add(1);
    let second = rig.add(2);
    fs::copy(rig.ciphertext_path(&first), rig.ciphertext_path(&second)).unwrap();
    assert!(rig.read(&second).is_err());
}

#[test]
fn a_commitment_mismatch_is_detected() {
    let rig = Rig::new();
    let id = rig.add(1);
    // Everything authenticates (right key, right position), but the content is not what the
    // ledger committed to: only the commitment check can catch this.
    let keys = rig.keys.get(&id).unwrap();
    let other = seal(
        keys.key(),
        &record_aad(&id),
        br#"{"n":999,"synthetic":true}"#,
    )
    .unwrap();
    fs::write(rig.ciphertext_path(&id), other).unwrap();
    let err = rig.read(&id).err().unwrap();
    assert!(matches!(err, ShredError::CommitmentMismatch(_)), "{err}");
}

#[test]
fn non_json_content_is_reported_without_echoing_it() {
    let rig = Rig::new();
    let id = rig.add(1);
    let keys = rig.keys.get(&id).unwrap();
    let junk = seal(keys.key(), &record_aad(&id), b"SECRET-MARKER not json").unwrap();
    fs::write(rig.ciphertext_path(&id), junk).unwrap();
    let err = rig.read(&id).err().unwrap();
    assert!(matches!(err, ShredError::NotJson(_)));
    assert!(!err.to_string().contains("SECRET"));
}

#[test]
fn the_wrong_kek_is_refused_when_the_store_is_opened() {
    let rig = Rig::new();
    assert!(KeyStore::open(rig.keys.path(), Kek::generate().unwrap()).is_err());
}

#[test]
fn unknown_and_non_payload_records_get_distinct_errors() {
    let rig = Rig::new();
    rig.add(1);
    let missing = RecordId::new(rig.case, 99);
    assert!(matches!(
        rig.read(&missing).err().unwrap(),
        ShredError::NoSuchEntry(_)
    ));
    let other_case = RecordId::new(CaseId::random().unwrap(), 1);
    assert!(matches!(
        rig.read(&other_case).err().unwrap(),
        ShredError::NoSuchEntry(_)
    ));
    let genesis = RecordId::new(rig.ledger.entries().unwrap()[0].case_id, 0);
    assert!(matches!(
        rig.read(&genesis).err().unwrap(),
        ShredError::NotAPayloadEntry(_)
    ));
    // Shredding something that never existed changes nothing.
    let before = fs::read(rig.ledger.path()).unwrap();
    assert!(shred_record(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &missing,
        ActorRole::Custodian
    )
    .is_err());
    assert_eq!(fs::read(rig.ledger.path()).unwrap(), before);
}

#[test]
fn a_shred_event_itself_cannot_be_read_or_shredded() {
    let rig = Rig::new();
    let id = rig.add(1);
    let done = rig.shred(&id);
    let event_id = RecordId::new(rig.case, done.recorded_at_seq);
    assert!(matches!(
        rig.read(&event_id).err().unwrap(),
        ShredError::NotAPayloadEntry(_)
    ));
    assert!(shred_record(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &event_id,
        ActorRole::Custodian
    )
    .is_err());
}

#[test]
fn a_restored_key_store_cannot_bring_a_shredded_record_back() {
    let rig = Rig::new();
    let keep = rig.add(1);
    let doomed = rig.add(2);

    // A backup of both stores, taken before shredding.
    let backup_keys = rig.dir.path().join("keys-backup");
    let backup_payloads = rig.dir.path().join("payloads-backup");
    for (from, to) in [
        (rig.keys.path(), &backup_keys),
        (rig.payloads.path(), &backup_payloads),
    ] {
        fs::create_dir(to).unwrap();
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
        }
    }

    rig.shred(&doomed);

    // Restore both over the live stores.
    for (from, to) in [
        (&backup_keys, rig.keys.path()),
        (&backup_payloads, rig.payloads.path()),
    ] {
        for entry in fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let target = to.join(entry.file_name());
            let _ = fs::remove_file(&target);
            fs::copy(entry.path(), &target).unwrap();
        }
    }
    // The key and ciphertext are back on disk, and the key store hands the key out again...
    assert!(rig.ciphertext_path(&doomed).exists());
    // ...but the ledger is believed over the key store.
    assert!(matches!(
        rig.read(&doomed).err().unwrap(),
        ShredError::Shredded(_)
    ));

    let report = replay_shredded(&rig.ledger, &rig.keys, &rig.payloads).unwrap();
    assert_eq!(report.shred_events, 1);
    assert_eq!(report.keys_destroyed, 1);
    assert_eq!(report.ciphertexts_deleted, 1);
    assert!(!rig.ciphertext_path(&doomed).exists());
    assert!(rig.keys.get(&doomed).is_err());
    assert!(rig.read(&keep).is_ok());

    // Replay is repeatable.
    let again = replay_shredded(&rig.ledger, &rig.keys, &rig.payloads).unwrap();
    assert_eq!((again.keys_destroyed, again.ciphertexts_deleted), (0, 0));
}

#[test]
fn replay_skips_records_a_restored_store_never_held() {
    let rig = Rig::new();
    let id = rig.add(1);
    rig.shred(&id);
    // A fresh, empty pair of stores, as after restoring a backup from before the record existed.
    let fresh_keys =
        KeyStore::create(rig.dir.path().join("keys2"), Kek::generate().unwrap()).unwrap();
    let fresh_payloads = PayloadStore::create(rig.dir.path().join("payloads2")).unwrap();
    let report = replay_shredded(&rig.ledger, &fresh_keys, &fresh_payloads).unwrap();
    assert_eq!(
        (
            report.shred_events,
            report.keys_destroyed,
            report.ciphertexts_deleted
        ),
        (1, 0, 0)
    );
}

#[test]
fn every_record_has_its_own_key_nonce_and_salt() {
    let rig = Rig::new();
    let a = rig.add(1);
    let b = rig.add(1); // same payload, different record
    let (ka, kb) = (rig.keys.get(&a).unwrap(), rig.keys.get(&b).unwrap());
    assert_ne!(ka.key().expose(), kb.key().expose());
    assert_ne!(ka.salt().expose(), kb.salt().expose());
    let entries = rig.ledger.entries().unwrap();
    // Same content, different commitments: the salt stops equal payloads from being linked.
    assert_ne!(entries[1].payload_commitment, entries[2].payload_commitment);
    let (ca, cb) = (
        fs::read(rig.ciphertext_path(&a)).unwrap(),
        fs::read(rig.ciphertext_path(&b)).unwrap(),
    );
    assert_ne!(ca[4..16], cb[4..16], "two records shared a nonce");
}

#[test]
fn plaintext_and_keys_never_reach_the_ledger_or_the_stores_in_clear() {
    let rig = Rig::new();
    let marker = "SYNTHETIC-MARKER-DO-NOT-LEAK";
    let added = append_with_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        rig.case,
        EventType::OrderIssued,
        ActorRole::Lawyer,
        &json!({"note": marker}),
    )
    .unwrap();
    let keys = rig.keys.get(&added.record).unwrap();
    let key_hex: String = keys
        .key()
        .expose()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let mut files = vec![rig.ledger.path().to_path_buf()];
    for dir in [rig.keys.path(), rig.payloads.path()] {
        files.extend(fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()));
    }
    for file in files {
        let bytes = fs::read(&file).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            !text.contains(marker),
            "{} holds the payload",
            file.display()
        );
        assert!(
            !text.contains(&key_hex),
            "{} holds a key in hex",
            file.display()
        );
        assert!(
            !bytes.windows(32).any(|w| w == keys.key().expose()),
            "{} holds a raw key",
            file.display()
        );
    }
}

#[test]
fn error_and_debug_text_never_contains_content_or_keys() {
    let rig = Rig::new();
    let marker = "SYNTHETIC-MARKER-DO-NOT-LEAK";
    let added = append_with_payload(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        rig.case,
        EventType::OrderIssued,
        ActorRole::Lawyer,
        &json!({"note": marker}),
    )
    .unwrap();
    let mut texts = vec![format!("{:?}", rig.keys), format!("{:?}", added)];
    fs::write(rig.ciphertext_path(&added.record), b"damaged").unwrap();
    let err = rig.read(&added.record).err().unwrap();
    texts.push(err.to_string());
    texts.push(format!("{err:?}"));
    for text in texts {
        assert!(!text.contains(marker), "{text}");
    }
}

#[test]
fn a_ledger_that_fails_verification_is_not_read_through() {
    let rig = Rig::new();
    let id = rig.add(1);
    fs::write(rig.ledger.path(), b"not a ledger\n").unwrap();
    assert!(matches!(
        rig.read(&id).err().unwrap(),
        ShredError::Ledger(_)
    ));
    assert!(shred_record(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &id,
        ActorRole::Custodian
    )
    .is_err());
    // A refused shred destroys nothing.
    assert!(rig.ciphertext_path(&id).exists());
    assert!(rig.keys.get(&id).is_ok());
}

#[test]
fn concurrent_adds_each_bind_to_their_own_seq() {
    let rig = std::sync::Arc::new(Rig::new());
    let handles: Vec<_> = (0..8)
        .map(|n| {
            let rig = std::sync::Arc::clone(&rig);
            std::thread::spawn(move || rig.add(n))
        })
        .collect();
    let ids: Vec<RecordId> = handles.into_iter().map(|h| h.join().unwrap()).collect();
    let mut seqs: Vec<u64> = ids.iter().map(RecordId::seq).collect();
    seqs.sort_unstable();
    assert_eq!(seqs, (1..=8).collect::<Vec<_>>());
    for id in &ids {
        assert!(rig.read(id).is_ok(), "{id} did not read back");
    }
    assert!(rig.ledger_verifies());
}
