// SPDX-License-Identifier: AGPL-3.0-or-later
//! KEK rotation (Patch 20, ADR-0016): real stores on disk, synthetic payloads.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nancy::ledger::{ActorRole, CaseId, EventType, Ledger};
use nancy::shred::{
    append_with_payload, read_payload, rotate_kek, shred_record, Kek, KeyStore, KeyStoreError,
    PayloadStore, RecordId, RotateError, ShredError,
};
use serde_json::json;

const MARKER: &str = "SYNTHETIC-MARKER-DO-NOT-LEAK";

struct Rig {
    dir: tempfile::TempDir,
    ledger: Ledger,
    payloads: PayloadStore,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        for sub in ["custody-old", "custody-new"] {
            fs::create_dir(dir.path().join(sub)).unwrap();
        }
        let ledger = Ledger::init(dir.path().join("t.ledger.jsonl")).unwrap();
        let payloads = PayloadStore::create(dir.path().join("payloads")).unwrap();
        let kek = Kek::create(&dir.path().join("custody-old/t.kek")).unwrap();
        KeyStore::create(dir.path().join("keys"), kek).unwrap();
        Rig {
            dir,
            ledger,
            payloads,
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn old(&self) -> KeyStore {
        self.open("keys", "custody-old/t.kek").unwrap()
    }

    fn open(&self, store: &str, kek: &str) -> Result<KeyStore, KeyStoreError> {
        KeyStore::open(self.path(store), Kek::load(&self.path(kek)).unwrap())
    }

    fn add(&self, keys: &KeyStore, n: i64) -> RecordId {
        append_with_payload(
            &self.ledger,
            keys,
            &self.payloads,
            CaseId::random().unwrap(),
            EventType::Reported,
            ActorRole::Custodian,
            &json!({"synthetic": MARKER, "n": n}),
        )
        .unwrap()
        .record
    }

    fn rotate(&self, old: &KeyStore) -> Result<nancy::shred::Rotation, RotateError> {
        rotate_kek(
            &self.ledger,
            old,
            &self.path("keys-2"),
            &self.path("custody-new/t.kek"),
        )
    }

    fn new_store(&self) -> KeyStore {
        self.open("keys-2", "custody-new/t.kek").unwrap()
    }
}

fn key_file(store: &Path, id: &RecordId, suffix: &str) -> PathBuf {
    store.join(format!("{}.{}.{suffix}", id.case_id(), id.seq()))
}

fn contents(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files: Vec<(String, Vec<u8>)> = fs::read_dir(dir)
        .unwrap()
        .map(|item| {
            let item = item.unwrap();
            (
                item.file_name().to_string_lossy().into_owned(),
                fs::read(item.path()).unwrap(),
            )
        })
        .collect();
    files.sort();
    files
}

#[test]
fn every_record_reads_under_the_new_kek_and_nothing_else_changes() {
    let rig = Rig::new();
    let old = rig.old();
    let records: Vec<RecordId> = (0..4).map(|n| rig.add(&old, n)).collect();
    let ledger = fs::read(rig.ledger.path()).unwrap();
    let payloads = contents(rig.payloads.path());

    let done = rig.rotate(&old).unwrap();
    assert_eq!(done.carried, 4);
    assert_eq!(
        (
            done.shredded,
            done.left_behind,
            done.unrecorded,
            done.other_files
        ),
        (0, 0, 0, 0)
    );

    let new = rig.new_store();
    for id in &records {
        read_payload(&rig.ledger, &new, &rig.payloads, id).unwrap();
    }
    assert_eq!(fs::read(rig.ledger.path()).unwrap(), ledger);
    assert_eq!(contents(rig.payloads.path()), payloads);
    // The old KEK does not open the new store.
    assert!(matches!(
        rig.open("keys-2", "custody-old/t.kek").err(),
        Some(KeyStoreError::WrongKek)
    ));
    // And the new store accepts new records.
    let later = rig.add(&new, 9);
    read_payload(&rig.ledger, &new, &rig.payloads, &later).unwrap();
}

#[test]
fn the_old_store_is_retired_even_for_a_handle_that_was_already_open() {
    let rig = Rig::new();
    let old = rig.old();
    let id = rig.add(&old, 1);
    rig.rotate(&old).unwrap();

    assert!(matches!(
        rig.open("keys", "custody-old/t.kek").err(),
        Some(KeyStoreError::Retired)
    ));
    // A writer that opened the store before the rotation can neither add nor shred in it.
    let before = fs::read(rig.ledger.path()).unwrap();
    let added = append_with_payload(
        &rig.ledger,
        &old,
        &rig.payloads,
        CaseId::random().unwrap(),
        EventType::Reported,
        ActorRole::Custodian,
        &json!({"synthetic": true}),
    );
    assert!(matches!(
        added,
        Err(ShredError::Keys(KeyStoreError::Retired))
    ));
    let shredded = shred_record(&rig.ledger, &old, &rig.payloads, &id, ActorRole::Custodian);
    assert!(matches!(
        shredded,
        Err(ShredError::Keys(KeyStoreError::Retired))
    ));
    assert_eq!(fs::read(rig.ledger.path()).unwrap(), before);
    read_payload(&rig.ledger, &rig.new_store(), &rig.payloads, &id).unwrap();
}

#[test]
fn shredded_records_are_not_carried_even_if_a_restore_brought_their_keys_back() {
    let rig = Rig::new();
    let old = rig.old();
    let kept = rig.add(&old, 1);
    let gone = rig.add(&old, 2);
    let restored = rig.add(&old, 3);
    let backup = fs::read(key_file(&rig.path("keys"), &restored, "key")).unwrap();
    for id in [&gone, &restored] {
        shred_record(&rig.ledger, &old, &rig.payloads, id, ActorRole::Custodian).unwrap();
    }
    // A restore from before the shred: the key is back, the marker is not.
    fs::write(key_file(&rig.path("keys"), &restored, "key"), backup).unwrap();
    fs::remove_file(key_file(&rig.path("keys"), &restored, "shredded")).unwrap();

    let done = rig.rotate(&old).unwrap();
    assert_eq!((done.carried, done.shredded, done.left_behind), (1, 2, 1));
    let new = rig.new_store();
    read_payload(&rig.ledger, &new, &rig.payloads, &kept).unwrap();
    for id in [&gone, &restored] {
        assert!(!key_file(&rig.path("keys-2"), id, "key").exists());
        assert!(key_file(&rig.path("keys-2"), id, "shredded").exists());
        assert!(matches!(
            read_payload(&rig.ledger, &new, &rig.payloads, id),
            Err(ShredError::Shredded(_))
        ));
    }
}

#[test]
fn nothing_is_overwritten_and_the_new_kek_stays_out_of_the_stores() {
    let rig = Rig::new();
    let old = rig.old();
    rig.add(&old, 1);
    fs::write(rig.path("custody-new/t.kek"), b"someone else's file").unwrap();
    assert!(matches!(rig.rotate(&old), Err(RotateError::Exists(_))));
    assert_eq!(
        fs::read(rig.path("custody-new/t.kek")).unwrap(),
        b"someone else's file"
    );
    assert!(!rig.path("keys-2").exists());

    let inside = rig.path("keys").join("new.kek");
    assert!(matches!(
        rotate_kek(&rig.ledger, &old, &rig.path("keys-2"), &inside),
        Err(RotateError::KekInsideStore)
    ));
    assert!(!inside.exists());
}

#[test]
fn a_damaged_key_stops_the_rotation_and_leaves_the_old_store_in_use() {
    let rig = Rig::new();
    let old = rig.old();
    let first = rig.add(&old, 1);
    let second = rig.add(&old, 2);
    let path = key_file(&rig.path("keys"), &second, "key");
    let mut bytes = fs::read(&path).unwrap();
    let last = bytes.len() - 1;
    bytes[last] ^= 1;
    fs::write(&path, bytes).unwrap();

    assert!(matches!(
        rig.rotate(&old),
        Err(RotateError::Keys(KeyStoreError::Damaged))
    ));
    assert!(!rig.path("keys-2").exists());
    assert!(!rig.path("custody-new/t.kek").exists());
    read_payload(&rig.ledger, &rig.old(), &rig.payloads, &first).unwrap();
}

#[test]
fn the_wrong_ledger_or_a_broken_one_is_refused() {
    let rig = Rig::new();
    let old = rig.old();
    rig.add(&old, 1);

    let other = Ledger::init(rig.path("other.ledger.jsonl")).unwrap();
    assert!(matches!(
        rotate_kek(
            &other,
            &old,
            &rig.path("keys-2"),
            &rig.path("custody-new/t.kek")
        ),
        Err(RotateError::WrongLedger)
    ));
    fs::write(rig.path("other.ledger.jsonl"), b"not a ledger\n").unwrap();
    assert!(matches!(
        rotate_kek(
            &other,
            &old,
            &rig.path("keys-2"),
            &rig.path("custody-new/t.kek")
        ),
        Err(RotateError::Ledger(_))
    ));
    assert!(!rig.path("keys-2").exists());
    assert!(!rig.path("custody-new/t.kek").exists());
    rig.old(); // still opens
}

#[test]
fn records_added_while_rotating_are_either_carried_or_refused() {
    let rig = Rig::new();
    let old = rig.old();
    for n in 0..5 {
        rig.add(&old, n);
    }
    std::thread::scope(|scope| {
        let writer = scope.spawn(|| {
            let keys = rig.old_or_retired();
            let Some(keys) = keys else { return };
            for n in 100..140 {
                let added = append_with_payload(
                    &rig.ledger,
                    &keys,
                    &rig.payloads,
                    CaseId::random().unwrap(),
                    EventType::Reported,
                    ActorRole::Custodian,
                    &json!({"synthetic": true, "n": n}),
                );
                match added {
                    Ok(_) => {}
                    Err(ShredError::Keys(KeyStoreError::Retired)) => break,
                    Err(other) => panic!("{other}"),
                }
            }
        });
        rig.rotate(&old).unwrap();
        writer.join().unwrap();
    });
    // Whatever made it into the ledger can be read with the new store.
    let new = rig.new_store();
    for entry in rig.ledger.entries().unwrap().iter().skip(1) {
        let id = RecordId::new(entry.case_id, entry.seq);
        read_payload(&rig.ledger, &new, &rig.payloads, &id).unwrap();
    }
}

impl Rig {
    fn old_or_retired(&self) -> Option<KeyStore> {
        match self.open("keys", "custody-old/t.kek") {
            Ok(keys) => Some(keys),
            Err(KeyStoreError::Retired) => None,
            Err(other) => panic!("{other}"),
        }
    }
}

#[test]
fn the_command_rotates_and_prints_no_secret() {
    let rig = Rig::new();
    let old = rig.old();
    let id = rig.add(&old, 1);
    drop(old);
    let run = |args: &[&std::ffi::OsStr]| {
        Command::new(env!("CARGO_BIN_EXE_nancy"))
            .args(args)
            .output()
            .unwrap()
    };
    let path = |name: &str| rig.path(name).into_os_string();
    let ledger = rig.ledger.path().as_os_str().to_owned();
    let (keys, payloads, kek) = (path("keys"), path("payloads"), path("custody-old/t.kek"));
    let (keys2, kek2) = (path("keys-2"), path("custody-new/t.kek"));
    let out = run(&[
        "shred".as_ref(),
        "rotate-kek".as_ref(),
        &ledger,
        "--keystore".as_ref(),
        &keys,
        "--payloads".as_ref(),
        &payloads,
        "--kek".as_ref(),
        &kek,
        "--new-keystore".as_ref(),
        &keys2,
        "--new-kek".as_ref(),
        &kek2,
    ]);
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success(), "{text}");
    assert!(text.contains("1 records now have their keys"), "{text}");
    assert!(text.contains("retired, not destroyed"), "{text}");
    for secret in [rig.path("custody-old/t.kek"), rig.path("custody-new/t.kek")] {
        let bytes = fs::read(secret).unwrap();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert!(!text.contains(&hex), "{text}");
    }
    assert!(!text.contains(MARKER), "{text}");

    let check = run(&[
        "shred".as_ref(),
        "check".as_ref(),
        &ledger,
        "--keystore".as_ref(),
        &keys2,
        "--payloads".as_ref(),
        &payloads,
        "--kek".as_ref(),
        &kek2,
        "--record-id".as_ref(),
        id.to_string().as_ref(),
    ]);
    assert!(check.status.success());
}
