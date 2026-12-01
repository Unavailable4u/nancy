// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tamper tests: the point of the patch. Every test here builds a synthetic ledger in memory,
//! damages it in one way and checks that the verifier names the right entry and rule.

mod common;

use common::{body_of, forge_line, join, lines, valid_ledger};
use nancy::ledger::{verify_bytes, ErrorKind, Report};
use serde_json::json;

const ENTRIES: usize = 6;

fn expect_error(raw: &[u8], seq: u64, kind: ErrorKind) -> Report {
    let report = verify_bytes(raw);
    let err = report
        .error
        .clone()
        .unwrap_or_else(|| panic!("expected {kind:?} at seq {seq}, got ok"));
    assert_eq!((err.seq, err.kind), (seq, kind), "{err}");
    report
}

#[test]
fn a_valid_ledger_verifies_and_reports_its_head() {
    let report = verify_bytes(&valid_ledger(ENTRIES));
    assert!(report.is_ok());
    assert_eq!(report.entries, ENTRIES as u64);
    assert_eq!(report.head.unwrap().seq, ENTRIES as u64 - 1);
}

#[test]
fn a_genesis_only_ledger_verifies() {
    let report = verify_bytes(&valid_ledger(1));
    assert!(report.is_ok());
    assert_eq!(report.head.unwrap().seq, 0);
}

// ---- the four tamper tests from the patch ------------------------------------------------------

/// "Change any byte in an entry." Every byte, several replacement values each, all rejected, and
/// the error points at the entry that holds the byte.
#[test]
fn changing_any_single_byte_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let owners: Vec<usize> = lines(&raw)
        .iter()
        .enumerate()
        .flat_map(|(index, line)| std::iter::repeat_n(index, line.len()))
        .collect();
    assert_eq!(owners.len(), raw.len());

    let mut checked = 0usize;
    for position in 0..raw.len() {
        let original = raw[position];
        let replacements = [original ^ 0x01, original ^ 0x20, b'\n', b' ', b'0', 0xff];
        for replacement in replacements {
            if replacement == original {
                continue;
            }
            let mut damaged = raw.clone();
            damaged[position] = replacement;
            let report = verify_bytes(&damaged);
            let err = report.error.unwrap_or_else(|| {
                panic!("byte {position} changed to {replacement:#04x} was not detected")
            });
            assert_eq!(
                err.seq, owners[position] as u64,
                "byte {position} -> {replacement:#04x}: {err}"
            );
            checked += 1;
        }
    }
    assert!(checked > 5_000, "only {checked} substitutions tried");
}

/// "Delete a middle entry."
#[test]
fn deleting_an_entry_is_detected() {
    let raw = valid_ledger(ENTRIES);
    for removed in 0..ENTRIES - 1 {
        let mut all = lines(&raw);
        all.remove(removed);
        // The entry that now sits where the removed one was has the wrong seq (and prev_hash).
        expect_error(&join(&all), removed as u64, ErrorKind::SeqNotContiguous);
    }
}

/// "Reorder two entries."
#[test]
fn reordering_two_entries_is_detected() {
    let raw = valid_ledger(ENTRIES);
    for first in 0..ENTRIES - 1 {
        let mut all = lines(&raw);
        all.swap(first, first + 1);
        expect_error(&join(&all), first as u64, ErrorKind::SeqNotContiguous);
    }
}

/// "Duplicate an entry."
#[test]
fn duplicating_an_entry_is_detected() {
    let raw = valid_ledger(ENTRIES);
    for copied in 0..ENTRIES {
        let mut all = lines(&raw);
        let copy = all[copied].clone();
        all.insert(copied + 1, copy);
        expect_error(&join(&all), copied as u64 + 1, ErrorKind::SeqNotContiguous);
    }
}

// ---- the documented limit ---------------------------------------------------------------------

/// "Truncate the tail (verification passes; this is expected, which is why heads must be
/// anchored externally)." This test pins that limit so nobody "fixes" it by accident, and shows
/// what does catch it: the head no longer matches the one that was anchored.
#[test]
fn truncating_the_tail_passes_and_only_the_head_gives_it_away() {
    let raw = valid_ledger(ENTRIES);
    let anchored_head = verify_bytes(&raw).head.unwrap();
    let all = lines(&raw);
    for keep in 1..ENTRIES {
        let report = verify_bytes(&join(&all[..keep]));
        assert!(report.is_ok(), "keeping {keep} entries should still verify");
        let head = report.head.unwrap();
        assert_eq!(head.seq, keep as u64 - 1);
        assert_ne!(head.entry_hash, anchored_head.entry_hash);
    }
}

#[test]
fn a_cut_through_the_middle_of_a_line_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let boundaries: Vec<usize> = lines(&raw)
        .iter()
        .scan(0, |end, line| {
            *end += line.len();
            Some(*end)
        })
        .collect();
    for length in 1..raw.len() {
        let report = verify_bytes(&raw[..length]);
        assert_eq!(
            report.is_ok(),
            boundaries.contains(&length),
            "length {length}"
        );
    }
}

// ---- rules broken one at a time, with a correct hash on the broken entry -----------------------

#[test]
fn wrong_prev_hash_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 3);
    body["prev_hash"] = json!("ab".repeat(32));
    let mut all = lines(&raw);
    all[3] = forge_line(body);
    expect_error(&join(&all), 3, ErrorKind::PrevHashMismatch);
}

#[test]
fn a_seq_that_is_not_the_line_number_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body["seq"] = json!(7);
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::SeqNotContiguous);
}

#[test]
fn an_invalid_event_type_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body["event_type"] = json!("approved");
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::BadEventType);
}

#[test]
fn a_role_that_is_a_name_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body["actor_role"] = json!("alice");
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::BadActorRole);
}

#[test]
fn a_case_id_that_is_not_a_random_uuid_is_detected() {
    // A receipt, a report id or anything else that is not a UUID version 4 (red lines 3 and 9).
    for bad in [
        "receipt-5821 4407 1930 2276",
        "00000000-0000-0000-0000-000000000000",
        "12345",
    ] {
        let raw = valid_ledger(ENTRIES);
        let mut body = body_of(&raw, 2);
        body["case_id"] = json!(bad);
        let mut all = lines(&raw);
        all[2] = forge_line(body);
        expect_error(&join(&all), 2, ErrorKind::BadCaseId);
    }
}

#[test]
fn time_going_backwards_is_flagged() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 3);
    body["ts"] = json!("2025-12-31T23:59:59Z");
    let mut all = lines(&raw);
    all[3] = forge_line(body);
    expect_error(&join(&all), 3, ErrorKind::TimeWentBackwards);
}

#[test]
fn equal_timestamps_are_allowed() {
    // Two events in the same second are normal; only going backwards is wrong.
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 3);
    body["ts"] = body_of(&raw, 2)["ts"].clone();
    let mut all = lines(&raw);
    all[3] = forge_line(body);
    // Entry 3 is fine now; entry 4 breaks only because its prev_hash points at the old entry 3.
    expect_error(&join(&all), 4, ErrorKind::PrevHashMismatch);
}

#[test]
fn an_impossible_date_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 1);
    body["ts"] = json!("2026-02-30T00:00:00Z");
    let mut all = lines(&raw);
    all[1] = forge_line(body);
    expect_error(&join(&all), 1, ErrorKind::BadTimestamp);
}

#[test]
fn an_extra_field_is_detected_so_no_free_text_can_ride_along() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body["note"] = json!("call back on 555-0100");
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::WrongFields);
}

#[test]
fn a_missing_field_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body.as_object_mut().unwrap().remove("actor_role");
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::WrongFields);
}

#[test]
fn a_float_anywhere_in_an_entry_is_detected() {
    let raw = valid_ledger(ENTRIES);
    // Written by hand: canonical() would refuse to produce a float, which is the point.
    let text = String::from_utf8(lines(&raw)[2].clone())
        .unwrap()
        .replace("\"v\":1", "\"v\":1.0");
    let mut all = lines(&raw);
    all[2] = text.into_bytes();
    expect_error(&join(&all), 2, ErrorKind::NotCanonical);
}

#[test]
fn an_unsupported_version_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body["v"] = json!(2);
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::UnsupportedVersion);
}

// ---- genesis rules -----------------------------------------------------------------------------

#[test]
fn an_empty_file_has_no_genesis() {
    expect_error(b"", 0, ErrorKind::Empty);
}

#[test]
fn the_first_entry_must_be_the_genesis_event() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 0);
    body["event_type"] = json!("reported");
    let mut all = lines(&raw);
    all[0] = forge_line(body);
    expect_error(&join(&all), 0, ErrorKind::GenesisRule);
}

#[test]
fn the_genesis_event_may_not_appear_again() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 2);
    body["event_type"] = json!("ledger_initialised");
    let mut all = lines(&raw);
    all[2] = forge_line(body);
    expect_error(&join(&all), 2, ErrorKind::GenesisRule);
}

#[test]
fn the_genesis_commitment_must_be_all_zeros() {
    let raw = valid_ledger(ENTRIES);
    let mut body = body_of(&raw, 0);
    body["payload_commitment"] = json!("11".repeat(32));
    let mut all = lines(&raw);
    all[0] = forge_line(body);
    expect_error(&join(&all), 0, ErrorKind::GenesisRule);
}

// ---- the strict-line rule: every stored line is exactly canonical(entry) + "\n" ----------------

#[test]
fn a_missing_final_newline_is_detected() {
    let mut raw = valid_ledger(ENTRIES);
    raw.pop();
    expect_error(&raw, ENTRIES as u64 - 1, ErrorKind::NotNewlineTerminated);
}

#[test]
fn an_extra_blank_line_is_detected() {
    let mut raw = valid_ledger(ENTRIES);
    raw.push(b'\n');
    expect_error(&raw, ENTRIES as u64, ErrorKind::NotJson);
}

#[test]
fn windows_line_endings_are_detected() {
    // JSON allows trailing whitespace, so the line parses; it is not the canonical form.
    let text = String::from_utf8(valid_ledger(ENTRIES))
        .unwrap()
        .replace('\n', "\r\n");
    expect_error(text.as_bytes(), 0, ErrorKind::NotCanonical);
}

#[test]
fn whitespace_between_tokens_is_detected() {
    let raw = valid_ledger(ENTRIES);
    let mut all = lines(&raw);
    all[2] = String::from_utf8(all[2].clone())
        .unwrap()
        .replacen(",\"", ", \"", 1)
        .into_bytes();
    expect_error(&join(&all), 2, ErrorKind::NotCanonical);
}

#[test]
fn keys_out_of_order_are_detected() {
    let raw = valid_ledger(ENTRIES);
    let value = common::parse_line(&lines(&raw)[2]);
    let object = value.as_object().unwrap();
    let mut keys: Vec<&String> = object.keys().collect();
    keys.reverse();
    let body: Vec<String> = keys
        .iter()
        .map(|k| format!("\"{k}\":{}", serde_json::to_string(&object[*k]).unwrap()))
        .collect();
    let mut all = lines(&raw);
    all[2] = format!("{{{}}}\n", body.join(",")).into_bytes();
    expect_error(&join(&all), 2, ErrorKind::NotCanonical);
}

#[test]
fn upper_case_hex_is_detected() {
    // An upper-case digit is still valid JSON and still "canonical" text, so only the field
    // rule (64 lowercase hex characters) can catch it.
    let raw = valid_ledger(ENTRIES);
    let mut all = lines(&raw);
    let mut text = String::from_utf8(all[2].clone()).unwrap();
    let marker = "\"prev_hash\":\"";
    let start = text.find(marker).unwrap() + marker.len();
    let offset = text[start..start + 64]
        .find(|c: char| c.is_ascii_lowercase())
        .unwrap();
    let upper = text[start + offset..=start + offset].to_ascii_uppercase();
    text.replace_range(start + offset..=start + offset, &upper);
    all[2] = text.into_bytes();
    expect_error(&join(&all), 2, ErrorKind::BadHash);
}

#[test]
fn duplicate_keys_in_a_line_are_detected() {
    // The parser keeps the last of two equal keys, so without the canonical-form comparison a
    // line could say one thing to the verifier and another to a different parser.
    let raw = valid_ledger(ENTRIES);
    let mut all = lines(&raw);
    let text = String::from_utf8(all[2].clone()).unwrap();
    let first_field = &text[1..text.find(',').unwrap()];
    all[2] = format!("{{{first_field},{}", &text[1..]).into_bytes();
    expect_error(&join(&all), 2, ErrorKind::NotCanonical);
}

#[test]
fn a_byte_order_mark_is_detected() {
    let mut raw = vec![0xEF, 0xBB, 0xBF];
    raw.extend(valid_ledger(ENTRIES));
    expect_error(&raw, 0, ErrorKind::NotJson);
}

#[test]
fn invalid_utf8_is_detected() {
    let mut raw = valid_ledger(ENTRIES);
    raw[40] = 0xC3; // a lone lead byte
    raw[41] = 0x28;
    let report = verify_bytes(&raw);
    assert_eq!(report.error.unwrap().seq, 0);
}

#[test]
fn error_text_names_the_entry_and_the_rule() {
    let mut raw = valid_ledger(ENTRIES);
    let all = lines(&raw);
    let position = all[0].len() + all[1].len() + 20;
    raw[position] ^= 0x01;
    let err = verify_bytes(&raw).error.unwrap();
    assert!(err.to_string().starts_with("seq 2: "), "{err}");
}

#[test]
fn the_report_counts_entries_before_the_first_problem() {
    let raw = valid_ledger(ENTRIES);
    let mut all = lines(&raw);
    all.swap(3, 4);
    let report = verify_bytes(&join(&all));
    assert_eq!(report.entries, 3);
    assert_eq!(report.head.unwrap().seq, 2);
}
