// SPDX-License-Identifier: AGPL-3.0-or-later
//! Property tests for crypto-shredding (Patch 07, add-on C).
//!
//! Inputs are synthetic payloads and ids only: proptest prints failing inputs, so nothing here
//! may be a real value, and key bytes always come from the code under test, never from a
//! generated input (red line 11). Cases are kept modest so the file runs in well under a minute.

use std::fs;

use nancy::ledger::{ActorRole, CaseId, EventType, Ledger};
use nancy::shred::crypto::{open, seal, MAGIC, NONCE_LEN, TAG_LEN};
use nancy::shred::{
    append_with_payload, read_payload, record_aad, shred_record, DataKey, Kek, KeyStore,
    PayloadStore, RecordId,
};
use proptest::prelude::*;
use serde_json::{json, Value};

/// A synthetic payload: a small JSON object of lowercase words and integers. No floats (the
/// canonical form refuses them), nothing that looks like real data.
fn payload() -> impl Strategy<Value = Value> {
    proptest::collection::btree_map(
        "[a-z]{1,8}",
        prop_oneof![
            any::<i32>().prop_map(|n| json!(n)),
            "[a-z ]{0,24}".prop_map(|text| json!(text)),
            any::<bool>().prop_map(|flag| json!(flag)),
        ],
        0..6,
    )
    .prop_map(|map| Value::Object(map.into_iter().collect()))
}

fn case_and_seq() -> impl Strategy<Value = (CaseId, u64)> {
    (any::<[u8; 16]>(), any::<u64>()).prop_map(|(bytes, seq)| {
        // Any 16 random bytes become a valid version 4 id once the version and variant are set.
        let mut bytes = bytes;
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        let text = format!(
            "{}-{}-{}-{}-{}",
            &hex[0..8],
            &hex[8..12],
            &hex[12..16],
            &hex[16..20],
            &hex[20..32]
        );
        (text.parse().expect("a well-formed version 4 id"), seq)
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Encrypt then decrypt returns the payload, for any bytes and any id.
    #[test]
    fn encrypt_then_decrypt_round_trips(
        plaintext in proptest::collection::vec(any::<u8>(), 0..2048),
        (case, seq) in case_and_seq(),
    ) {
        let key = DataKey::generate().unwrap();
        let aad = record_aad(&RecordId::new(case, seq));
        let sealed = seal(&key, &aad, &plaintext).unwrap();
        prop_assert_eq!(&open(&key, &aad, &sealed).unwrap()[..], &plaintext[..]);
    }

    /// Flipping any single bit of the ciphertext, nonce, tag or magic makes decryption fail.
    #[test]
    fn flipping_any_bit_of_the_sealed_value_fails(
        plaintext in proptest::collection::vec(any::<u8>(), 0..256),
        (case, seq) in case_and_seq(),
        position in any::<proptest::sample::Index>(),
        bit in 0u8..8,
    ) {
        let key = DataKey::generate().unwrap();
        let aad = record_aad(&RecordId::new(case, seq));
        let mut sealed = seal(&key, &aad, &plaintext).unwrap();
        prop_assert_eq!(sealed.len(), MAGIC.len() + NONCE_LEN + plaintext.len() + TAG_LEN);
        let at = position.index(sealed.len());
        sealed[at] ^= 1 << bit;
        prop_assert!(open(&key, &aad, &sealed).is_err());
    }

    /// Flipping any single bit of the associated data makes decryption fail.
    #[test]
    fn flipping_any_bit_of_the_associated_data_fails(
        plaintext in proptest::collection::vec(any::<u8>(), 0..256),
        (case, seq) in case_and_seq(),
        position in any::<proptest::sample::Index>(),
        bit in 0u8..8,
    ) {
        let key = DataKey::generate().unwrap();
        let aad = record_aad(&RecordId::new(case, seq));
        let sealed = seal(&key, &aad, &plaintext).unwrap();
        let mut wrong = aad.clone();
        let at = position.index(wrong.len());
        wrong[at] ^= 1 << bit;
        prop_assert!(open(&key, &wrong, &sealed).is_err());
    }

    /// Two records never get the same associated data, and one record never gets two.
    #[test]
    fn associated_data_names_exactly_one_record(
        (case_a, seq_a) in case_and_seq(),
        (case_b, seq_b) in case_and_seq(),
    ) {
        let (a, b) = (RecordId::new(case_a, seq_a), RecordId::new(case_b, seq_b));
        prop_assert_eq!(record_aad(&a) == record_aad(&b), a == b);
    }
}

proptest! {
    // These build a ledger and stores on disk, so fewer cases.
    #![proptest_config(ProptestConfig::with_cases(24))]

    /// Add several records, shred one: the ledger still verifies, the shredded record cannot be
    /// read in any way, and every other record is still readable and unchanged.
    #[test]
    fn shredding_one_record_leaves_the_rest_readable(
        payloads in proptest::collection::vec(payload(), 1..6),
        pick in any::<proptest::sample::Index>(),
    ) {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::init(dir.path().join("p.ledger.jsonl")).unwrap();
        let keys = KeyStore::create(dir.path().join("keys"), Kek::generate().unwrap()).unwrap();
        let store = PayloadStore::create(dir.path().join("payloads")).unwrap();
        let case = CaseId::random().unwrap();

        let ids: Vec<RecordId> = payloads
            .iter()
            .map(|p| {
                append_with_payload(
                    &ledger, &keys, &store, case,
                    EventType::Promoted, ActorRole::Custodian, p,
                )
                .unwrap()
                .record
            })
            .collect();
        for (id, expected) in ids.iter().zip(&payloads) {
            let read = read_payload(&ledger, &keys, &store, id).unwrap();
            prop_assert_eq!(&read.to_value().unwrap(), expected);
        }

        let doomed = pick.index(ids.len());
        shred_record(&ledger, &keys, &store, &ids[doomed], ActorRole::Custodian).unwrap();

        prop_assert!(ledger.verify().unwrap().is_ok());
        prop_assert!(read_payload(&ledger, &keys, &store, &ids[doomed]).is_err());
        prop_assert!(keys.get(&ids[doomed]).is_err());
        prop_assert!(store.get(&ids[doomed]).is_err());
        for (index, (id, expected)) in ids.iter().zip(&payloads).enumerate() {
            if index == doomed {
                continue;
            }
            let read = read_payload(&ledger, &keys, &store, id).unwrap();
            prop_assert_eq!(&read.to_value().unwrap(), expected);
        }
        // Nothing left in the payload store for the shredded record, under any name.
        let stem = format!("{}.{}", ids[doomed].case_id(), ids[doomed].seq());
        let leftovers = fs::read_dir(store.path())
            .unwrap()
            .filter(|e| e.as_ref().unwrap().file_name().to_string_lossy().starts_with(&stem))
            .count();
        prop_assert_eq!(leftovers, 0);
    }

    /// Two records with the same payload still get different commitments and ciphertexts.
    #[test]
    fn equal_payloads_do_not_look_equal(value in payload()) {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::init(dir.path().join("p.ledger.jsonl")).unwrap();
        let keys = KeyStore::create(dir.path().join("keys"), Kek::generate().unwrap()).unwrap();
        let store = PayloadStore::create(dir.path().join("payloads")).unwrap();
        let case = CaseId::random().unwrap();
        let add = || append_with_payload(
            &ledger, &keys, &store, case,
            EventType::Promoted, ActorRole::Custodian, &value,
        ).unwrap();
        let (a, b) = (add(), add());
        prop_assert_ne!(a.entry.payload_commitment, b.entry.payload_commitment);
        prop_assert_ne!(store.get(&a.record).unwrap(), store.get(&b.record).unwrap());
    }
}
