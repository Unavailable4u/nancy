// SPDX-License-Identifier: AGPL-3.0-or-later
//! Helpers shared by the ledger tests. Everything here is synthetic.
#![allow(dead_code)]

use nancy::ledger::canonical::canonical;
use nancy::ledger::entry::entry_hash_of_body;
use nancy::ledger::{ActorRole, CaseId, Entry, EventType, Hex32, Timestamp};
use serde_json::Value;

/// 2026-01-01T00:00:00Z plus `offset` seconds.
pub fn ts(offset: i64) -> Timestamp {
    Timestamp::from_unix(1_767_225_600 + offset).unwrap()
}

pub fn commitment(label: &str) -> Hex32 {
    use sha2::{Digest, Sha256};
    Hex32::from_bytes(Sha256::digest(label.as_bytes()).into())
}

const EVENTS: [EventType; 5] = [
    EventType::Reported,
    EventType::Triaged,
    EventType::Promoted,
    EventType::RequestSent,
    EventType::ResponseReceived,
];

/// A valid ledger of `count` entries (genesis plus `count - 1`), one second apart.
pub fn valid_ledger(count: usize) -> Vec<u8> {
    let mut raw = Vec::new();
    let genesis = Entry::genesis(ts(0), CaseId::random().unwrap()).unwrap();
    raw.extend(genesis.to_line().unwrap());
    let mut prev = genesis.entry_hash;
    let case = CaseId::random().unwrap();
    for seq in 1..count {
        let entry = Entry::new(
            seq as u64,
            ts(seq as i64),
            case,
            EVENTS[(seq - 1) % EVENTS.len()],
            ActorRole::ALL[seq % ActorRole::ALL.len()],
            commitment(&format!("synthetic payload {seq}")),
            prev,
        )
        .unwrap();
        prev = entry.entry_hash;
        raw.extend(entry.to_line().unwrap());
    }
    raw
}

/// Split a ledger file into its lines, each with its trailing newline.
pub fn lines(raw: &[u8]) -> Vec<Vec<u8>> {
    raw.split_inclusive(|&b| b == b'\n')
        .map(<[u8]>::to_vec)
        .collect()
}

pub fn join(lines: &[Vec<u8>]) -> Vec<u8> {
    lines.concat()
}

/// The entry on a line, as a JSON value.
pub fn parse_line(line: &[u8]) -> Value {
    serde_json::from_slice(line).unwrap()
}

/// A line for `body` (an entry without `entry_hash`, possibly malformed in some chosen way) with
/// a correct `entry_hash` over that body, in canonical form. Lets a test break exactly one rule
/// and leave the hash valid, so the rule under test is the one that fires.
pub fn forge_line(mut body: Value) -> Vec<u8> {
    body.as_object_mut().unwrap().remove("entry_hash");
    let hash = entry_hash_of_body(&body).unwrap();
    body["entry_hash"] = Value::from(hash.to_string());
    let mut line = canonical(&body).unwrap();
    line.push(b'\n');
    line
}

/// The entry at `index` with `entry_hash` removed, ready to be edited and forged.
pub fn body_of(raw: &[u8], index: usize) -> Value {
    let mut value = parse_line(&lines(raw)[index]);
    value.as_object_mut().unwrap().remove("entry_hash");
    value
}

/// A scratch directory that is removed afterwards.
pub fn scratch() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}
