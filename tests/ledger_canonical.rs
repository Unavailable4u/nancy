// SPDX-License-Identifier: AGPL-3.0-or-later
//! Canonical JSON and the two hash constructions, against the shared vectors
//! (`tests/vectors/ledger-v1.json`) and against `jq -cS` as an independent method.

mod common;

use std::io::Write;
use std::process::{Command, Stdio};

use nancy::ledger::canonical::{canonical, CanonError};
use nancy::ledger::entry::entry_hash_of_body;
use nancy::ledger::{payload_commitment, Hex32};
use serde_json::{json, Value};

fn vectors() -> Value {
    let text = std::fs::read_to_string("tests/vectors/ledger-v1.json").unwrap();
    serde_json::from_str(&text).unwrap()
}

fn canon_text(text: &str) -> Result<String, CanonError> {
    let value: Value = serde_json::from_str(text).unwrap();
    canonical(&value).map(|bytes| String::from_utf8(bytes).unwrap())
}

#[test]
fn canonical_vectors_match() {
    let vectors = vectors();
    let list = vectors["canonical"].as_array().unwrap();
    assert!(list.len() >= 3, "the guide asks for at least three vectors");
    for vector in list {
        let name = vector["name"].as_str().unwrap();
        let got = canon_text(vector["input"].as_str().unwrap()).unwrap();
        assert_eq!(got, vector["expected"].as_str().unwrap(), "{name}");
    }
}

#[test]
fn rejected_vectors_are_refused() {
    let vectors = vectors();
    for vector in vectors["rejected"].as_array().unwrap() {
        let name = vector["name"].as_str().unwrap();
        let text = vector["input"].as_str().unwrap();
        // Either the text does not parse as JSON at all (NaN), or canonicalisation refuses it.
        if let Ok(value) = serde_json::from_str::<Value>(text) {
            assert!(canonical(&value).is_err(), "{name} was accepted");
        }
    }
}

#[test]
fn entry_hash_vectors_match() {
    let vectors = vectors();
    for vector in vectors["entry_hashes"].as_array().unwrap() {
        let name = vector["name"].as_str().unwrap();
        let got = entry_hash_of_body(&vector["body"]).unwrap();
        assert_eq!(
            got.to_string(),
            vector["entry_hash"].as_str().unwrap(),
            "{name}"
        );
    }
}

#[test]
fn commitment_vectors_match() {
    let vectors = vectors();
    for vector in vectors["commitments"].as_array().unwrap() {
        let name = vector["name"].as_str().unwrap();
        let salt_hex = vector["salt_hex"].as_str().unwrap();
        let salt_value: Hex32 = salt_hex.parse().unwrap();
        let got = payload_commitment(salt_value.as_bytes(), &vector["payload"]).unwrap();
        assert_eq!(
            got.to_string(),
            vector["commitment"].as_str().unwrap(),
            "{name}"
        );
    }
}

/// Step 3 of the patch: check the vectors by an independent method, `jq -cS`. Skipped, loudly,
/// where jq is not installed (GitHub's Ubuntu runners have it).
#[test]
fn canonical_vectors_agree_with_jq() {
    let mut checked = 0;
    for vector in vectors()["canonical"].as_array().unwrap() {
        if vector["jq"] == json!(false) {
            continue; // jq's output differs from the canonical form on purpose here
        }
        let name = vector["name"].as_str().unwrap();
        let child = Command::new("jq")
            .args(["-cS", "."])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn();
        let Ok(mut child) = child else {
            eprintln!("skipped: jq is not installed");
            return;
        };
        child
            .stdin
            .take()
            .unwrap()
            .write_all(vector["input"].as_str().unwrap().as_bytes())
            .unwrap();
        let out = child.wait_with_output().unwrap();
        let jq = String::from_utf8(out.stdout).unwrap();
        assert_eq!(
            jq.trim_end_matches('\n'),
            vector["expected"].as_str().unwrap(),
            "{name}"
        );
        checked += 1;
    }
    assert!(checked >= 3);
}

#[test]
fn key_order_of_the_input_never_changes_the_output() {
    let a = canon_text(r#"{"a":1,"b":{"x":1,"y":2},"c":[1,2]}"#).unwrap();
    let b = canon_text(r#"{"c":[1,2],"b":{"y":2,"x":1},"a":1}"#).unwrap();
    assert_eq!(a, b);
}

#[test]
fn canonical_is_stable_under_reparsing() {
    for vector in vectors()["canonical"].as_array().unwrap() {
        let once = canon_text(vector["input"].as_str().unwrap()).unwrap();
        assert_eq!(canon_text(&once).unwrap(), once);
    }
}

#[test]
fn floats_are_rejected_wherever_they_are() {
    for text in [
        r#"{"a":{"b":[1,2,1.5]}}"#,
        "[0.0]",
        r#"{"n":1E3}"#,
        "-0",
        "1e-7",
    ] {
        assert_eq!(canon_text(text), Err(CanonError::Float), "{text}");
    }
}

#[test]
fn a_float_payload_cannot_be_committed() {
    let payload: Value = serde_json::from_str(r#"{"confidence": 0.97}"#).unwrap();
    assert_eq!(
        payload_commitment(&[7u8; 32], &payload),
        Err(CanonError::Float)
    );
}

#[test]
fn duplicate_keys_collapse_in_the_parser_and_the_verifier_catches_it() {
    // serde_json keeps the last value, so canonical form would silently lose the first. That is
    // why the verifier compares each stored line with its canonical form (ledger_verify.rs).
    assert_eq!(canon_text(r#"{"a":1,"a":2}"#).unwrap(), r#"{"a":2}"#);
}
