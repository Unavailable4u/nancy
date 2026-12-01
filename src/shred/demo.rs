// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy shred demo`: five synthetic records, one shredded, everything checked.
//!
//! Everything here is synthetic and lives in a temporary directory that is removed on exit.
//! Nothing is written to the repository. No key, salt or payload is ever printed (red line 11);
//! the demo prints lengths, record ids and results. The demo fails, with a non-zero exit code
//! from the CLI, if shredding ever stops doing what the design says.

use std::fmt;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::json;

use super::fsutil::create_private_dir;
use super::keystore::KeyStore;
use super::payloads::PayloadStore;
use super::secret::Kek;
use super::shred::{append_with_payload, read_payload, replay_shredded, shred_record};
use super::{KekError, RecordId, ShredError};
use crate::ledger::{ActorRole, CaseId, EventType, Ledger};

/// How the demo can fail.
#[derive(Debug)]
pub enum DemoError {
    Shred(ShredError),
    Kek(KekError),
    Io(io::Error),
    /// Something the design promises did not happen. This is a bug in Nancy, not in the input.
    Expectation(&'static str),
}

impl fmt::Display for DemoError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DemoError::Shred(err) => write!(f, "{err}"),
            DemoError::Kek(err) => write!(f, "{err}"),
            DemoError::Io(err) => write!(f, "{err}"),
            DemoError::Expectation(what) => write!(f, "FAIL: {what}"),
        }
    }
}

impl std::error::Error for DemoError {}

impl From<ShredError> for DemoError {
    fn from(err: ShredError) -> Self {
        DemoError::Shred(err)
    }
}

impl From<crate::ledger::StoreError> for DemoError {
    fn from(err: crate::ledger::StoreError) -> Self {
        DemoError::Shred(err.into())
    }
}

impl From<super::KeyStoreError> for DemoError {
    fn from(err: super::KeyStoreError) -> Self {
        DemoError::Shred(err.into())
    }
}

impl From<super::PayloadError> for DemoError {
    fn from(err: super::PayloadError) -> Self {
        DemoError::Shred(err.into())
    }
}

impl From<KekError> for DemoError {
    fn from(err: KekError) -> Self {
        DemoError::Kek(err)
    }
}

impl From<io::Error> for DemoError {
    fn from(err: io::Error) -> Self {
        DemoError::Io(err)
    }
}

fn expect(condition: bool, what: &'static str) -> Result<(), DemoError> {
    if condition {
        Ok(())
    } else {
        Err(DemoError::Expectation(what))
    }
}

/// A private temporary directory, removed (with everything in it) when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn create(base: &Path) -> Result<Scratch, DemoError> {
        let mut random = [0u8; 8];
        getrandom::fill(&mut random).map_err(|_| io::Error::other("no random bytes"))?;
        let name: String = random.iter().map(|b| format!("{b:02x}")).collect();
        let path = base.join(format!("nancy-shred-demo-{name}"));
        create_private_dir(&path)?;
        Ok(Scratch(path))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn copy_dir(from: &Path, to: &Path) -> io::Result<()> {
    create_private_dir(to)?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
}

const EVENTS: [EventType; 5] = [
    EventType::Promoted,
    EventType::OrderIssued,
    EventType::AttestationReceived,
    EventType::ChallengeRun,
    EventType::ResponseReceived,
];

/// Run the demo in the system's temporary directory, writing a narration to `out`. Returns `Ok`
/// only if every step behaved as the design says; the last line written is then `PASS: ...`.
pub fn run(out: &mut dyn Write) -> Result<(), DemoError> {
    run_in(out, &std::env::temp_dir())
}

/// [`run`], with the directory the demo's own temporary directory is made in.
pub fn run_in(out: &mut dyn Write, base: &Path) -> Result<(), DemoError> {
    let scratch = Scratch::create(base)?;
    let root = &scratch.0;

    writeln!(
        out,
        "== 1. Set up (synthetic data, in a temporary directory)"
    )?;
    // The KEK lives in a directory of its own, away from the data it protects (red line 15).
    let kek_dir = root.join("kek-custody");
    create_private_dir(&kek_dir)?;
    let kek = Kek::create(&kek_dir.join("demo.kek"))?;
    let keys = KeyStore::create(root.join("keystore"), kek)?;
    let payloads = PayloadStore::create(root.join("payloads"))?;
    let ledger = Ledger::init(root.join("demo.ledger.jsonl"))?;
    let case = CaseId::random().map_err(|_| io::Error::other("no random bytes"))?;
    writeln!(
        out,
        "key store, payload store, KEK and ledger created; the KEK is kept apart"
    )?;

    writeln!(
        out,
        "\n== 2. Add five records (encrypt, store, commit, append)"
    )?;
    let mut records = Vec::new();
    for (index, event) in EVENTS.iter().enumerate() {
        let number = i64::try_from(index + 1).unwrap_or(0);
        let added = append_with_payload(
            &ledger,
            &keys,
            &payloads,
            case,
            *event,
            ActorRole::Custodian,
            &json!({"synthetic": true, "record": number, "kind": event.as_str()}),
        )?;
        writeln!(
            out,
            "record {number}: ledger seq {} ({event})",
            added.entry.seq
        )?;
        records.push(added.record);
    }
    let third: RecordId = records[2];

    writeln!(
        out,
        "\n== 3. The ledger verifies, and every record decrypts and matches its commitment"
    )?;
    let report = ledger.verify()?;
    expect(report.is_ok(), "the ledger did not verify before shredding")?;
    writeln!(out, "ledger: {} entries, no problems found", report.entries)?;
    for (index, id) in records.iter().enumerate() {
        let payload = read_payload(&ledger, &keys, &payloads, id)?;
        writeln!(
            out,
            "record {}: decrypts, commitment matches ({} bytes)",
            index + 1,
            payload.as_bytes().len()
        )?;
    }

    writeln!(
        out,
        "\n== 4. Take copies, as a backup would: record 3's ciphertext, and the key store"
    )?;
    let ciphertext_copy = payloads.get(&third)?;
    let keystore_backup = root.join("keystore-backup");
    copy_dir(keys.path(), &keystore_backup)?;
    writeln!(
        out,
        "kept {} bytes of ciphertext and a copy of the key store",
        ciphertext_copy.len()
    )?;

    writeln!(out, "\n== 5. Shred record 3")?;
    let shredded = shred_record(&ledger, &keys, &payloads, &third, ActorRole::Custodian)?;
    expect(shredded.destroyed_now, "shredding destroyed nothing")?;
    expect(
        shredded.ledger_entry.is_some(),
        "shredding appended no ledger entry",
    )?;
    writeln!(
        out,
        "key, salt and ciphertext of record 3 destroyed; ledger seq {} (record_shredded) appended",
        shredded.recorded_at_seq
    )?;

    writeln!(out, "\n== 6. The ledger still verifies")?;
    let report = ledger.verify()?;
    expect(report.is_ok(), "the ledger did not verify after shredding")?;
    writeln!(out, "ledger: {} entries, no problems found", report.entries)?;

    writeln!(out, "\n== 7. Reading record 3 now fails")?;
    match read_payload(&ledger, &keys, &payloads, &third) {
        Err(err @ ShredError::Shredded(_)) => writeln!(out, "error: {err}")?,
        Err(_) => {
            return Err(DemoError::Expectation(
                "reading record 3 failed, but not as shredded",
            ))
        }
        Ok(_) => {
            return Err(DemoError::Expectation(
                "a shredded record could still be read",
            ))
        }
    }

    writeln!(out, "\n== 8. The other records are unaffected")?;
    for (index, id) in records.iter().enumerate().filter(|(index, _)| *index != 2) {
        read_payload(&ledger, &keys, &payloads, id)?;
        writeln!(out, "record {}: decrypts, commitment matches", index + 1)?;
    }

    writeln!(out, "\n== 9. Shredding again changes nothing")?;
    let again = shred_record(&ledger, &keys, &payloads, &third, ActorRole::Custodian)?;
    expect(
        !again.changed_anything(),
        "a repeated shred changed something",
    )?;
    writeln!(
        out,
        "record 3 was already shredded (ledger seq {}); nothing changed",
        again.recorded_at_seq
    )?;

    writeln!(out, "\n== 10. A surviving copy of the ciphertext is no use")?;
    expect(
        keys.get(&third).is_err(),
        "the key of a shredded record still exists",
    )?;
    writeln!(
        out,
        "the {} bytes kept in step 4 stay sealed: no key exists to open them",
        ciphertext_copy.len()
    )?;

    writeln!(
        out,
        "\n== 11. The risk, and the rule: restore the key store from the step 4 copy"
    )?;
    fs::remove_dir_all(keys.path())?;
    copy_dir(&keystore_backup, keys.path())?;
    expect(
        keys.get(&third).is_ok(),
        "the restored key store did not bring the key back",
    )?;
    writeln!(
        out,
        "the restored key store holds record 3's key again: a backup resurrects keys"
    )?;
    match read_payload(&ledger, &keys, &payloads, &third) {
        Err(ShredError::Shredded(_)) => {
            writeln!(out, "reading still fails, because the ledger says shredded and is believed over the key store")?
        }
        Err(_) | Ok(_) => return Err(DemoError::Expectation("a restored key was used for a shredded record")),
    }
    let replay = replay_shredded(&ledger, &keys, &payloads)?;
    expect(
        replay.keys_destroyed == 1,
        "replay did not destroy the resurrected key",
    )?;
    expect(keys.get(&third).is_err(), "the key survived the replay")?;
    writeln!(
        out,
        "replay of the ledger's record_shredded events destroyed {} key again",
        replay.keys_destroyed
    )?;
    for id in records.iter().filter(|id| **id != third) {
        read_payload(&ledger, &keys, &payloads, id)?;
    }

    writeln!(out, "\nThis is crypto-shredding, not legal deletion: copies outside Nancy (exports, screenshots,")?;
    writeln!(
        out,
        "backups of the key store made before shredding and kept elsewhere) are out of reach."
    )?;
    writeln!(out, "See docs/security/shredding-limits.md.")?;
    writeln!(
        out,
        "\nPASS: five records added; record 3 shredded; the ledger still verifies; record 3 cannot be read; the other four decrypt; a restored key store was caught and re-shredded"
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_demo_passes_and_prints_no_secrets() {
        let mut out = Vec::new();
        run(&mut out).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.lines().last().unwrap().starts_with("PASS: "), "{text}");
        assert!(text.contains("was shredded"));
        // Synthetic payload content is never echoed.
        assert!(!text.contains("synthetic\":true"));
        assert!(!text.contains("\"kind\""));
    }

    #[test]
    fn the_demo_cleans_up_after_itself() {
        let base = tempfile::tempdir().unwrap();
        run_in(&mut Vec::new(), base.path()).unwrap();
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
    }

    #[test]
    fn the_demo_cleans_up_after_a_failure_too() {
        // A base directory that does not exist makes the demo fail at its first step.
        let base = tempfile::tempdir().unwrap();
        let missing = base.path().join("missing");
        assert!(run_in(&mut Vec::new(), &missing).is_err());
        assert_eq!(fs::read_dir(base.path()).unwrap().count(), 0);
    }
}
