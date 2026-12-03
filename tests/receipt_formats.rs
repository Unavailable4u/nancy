// SPDX-License-Identifier: AGPL-3.0-or-later
//! The two receipt formats, read from files made by the tools everyone else uses (Patch 14).
//!
//! The vectors in `tests/vectors/receipts` were written by `openssl ts` and by the reference
//! OpenTimestamps library. These tests check that Nancy reads them, builds the same request as
//! OpenSSL, and does not panic or accept anything on damaged input.

mod common;

use common::{crafted_ots_proof, crafted_tsa_response, vector, EVIDENCE_SHA256};
use nancy::ledger::{Hex32, Timestamp};
use nancy::receipt::tsa::{build_request, inspect_response, TsaError};
use nancy::receipt::{inspect, inspect_as, Method, Proof, ReceiptError};

fn evidence_hash() -> Hex32 {
    EVIDENCE_SHA256.parse().unwrap()
}

#[test]
fn our_request_is_byte_for_byte_the_one_openssl_writes() {
    assert_eq!(build_request(&evidence_hash()), vector("evidence.tsq"));
}

#[test]
fn a_real_granted_response_is_read() {
    let info = inspect_response(&vector("evidence.tsr")).unwrap();
    assert_eq!(info.digest, evidence_hash());
    assert_eq!(
        info.gen_time,
        "2026-12-02T02:08:41Z".parse::<Timestamp>().unwrap()
    );
    assert!(!info.granted_with_modifications);
}

#[test]
fn a_real_rejection_is_reported_with_the_authoritys_words() {
    let err = inspect_response(&vector("rejected.tsr")).unwrap_err();
    match &err {
        TsaError::NotGranted { status, text } => {
            assert_eq!(*status, 2);
            assert_eq!(text, "Error during serial number generation.");
        }
        other => panic!("{other:?}"),
    }
    let text = err.to_string();
    assert!(text.contains("did not grant"), "{text}");
}

#[test]
fn the_request_is_not_a_receipt() {
    let err = inspect(&vector("evidence.tsq")).unwrap_err();
    assert!(matches!(err, ReceiptError::Tsa(_)), "{err:?}");
}

#[test]
fn the_kind_is_found_from_the_bytes() {
    let tsa = inspect(&vector("evidence.tsr")).unwrap();
    assert_eq!(tsa.method(), Method::Tsa);
    assert_eq!(tsa.digest(), evidence_hash());
    for name in ["pending.ots", "bitcoin.ots", "both.ots"] {
        let ots = inspect(&vector(name)).unwrap();
        assert_eq!(ots.method(), Method::Ots, "{name}");
        assert_eq!(ots.digest(), evidence_hash(), "{name}");
    }
}

#[test]
fn a_receipt_of_the_other_method_is_refused_when_one_is_named() {
    let err = inspect_as(Method::Ots, &vector("evidence.tsr")).unwrap_err();
    assert_eq!(
        err,
        ReceiptError::WrongMethod {
            expected: Method::Ots,
            found: Method::Tsa
        }
    );
    assert!(inspect_as(Method::Tsa, &vector("pending.ots")).is_err());
    assert!(inspect_as(Method::Tsa, &vector("evidence.tsr")).is_ok());
}

#[test]
fn the_crafted_helpers_read_back_like_the_real_thing() {
    let digest = evidence_hash();
    let tsa = crafted_tsa_response(&digest, "20261202020841Z");
    assert_eq!(inspect_response(&tsa).unwrap().digest, digest);
    assert_eq!(
        inspect_response(&tsa).unwrap().gen_time,
        inspect_response(&vector("evidence.tsr")).unwrap().gen_time
    );
    let Proof::Ots(pending) = inspect(&crafted_ots_proof(&digest, None)).unwrap() else {
        panic!("not ots");
    };
    assert!(!pending.is_complete());
    assert_eq!(pending.pending_calendars.len(), 1);
    let Proof::Ots(done) = inspect(&crafted_ots_proof(&digest, Some(123_456))).unwrap() else {
        panic!("not ots");
    };
    assert_eq!(done.bitcoin_heights, [123_456]);
}

#[test]
fn every_truncation_of_a_real_response_is_refused() {
    let full = vector("evidence.tsr");
    for cut in 0..full.len() {
        assert!(
            inspect_response(&full[..cut]).is_err(),
            "accepted a response cut at {cut} of {}",
            full.len()
        );
    }
}

#[test]
fn no_single_damaged_byte_makes_the_reader_panic_and_one_in_the_hash_is_never_accepted() {
    // Flip every byte of a real response in turn. The reader must never panic. Where it still
    // accepts the structure, it must not report the original hash unless the flipped byte lies
    // outside everything the reader looks at (the signature and certificates, which it does not
    // check; that is why `--ca-file` exists).
    let full = vector("evidence.tsr");
    let original = inspect_response(&full).unwrap();
    let mut accepted = 0;
    let mut changed_digest = 0;
    for at in 0..full.len() {
        let mut damaged = full.clone();
        damaged[at] ^= 0xff;
        if let Ok(info) = inspect_response(&damaged) {
            accepted += 1;
            if info.digest != original.digest {
                changed_digest += 1;
            }
        }
    }
    // Most of the 1550 bytes are certificates and the signature, which the reader skips.
    assert!(accepted > 1000, "{accepted}");
    // The 32 digest bytes are among those it reads: damaging any of them changes what it reports.
    assert_eq!(changed_digest, 32);
}

#[test]
fn every_truncation_and_flip_of_real_ots_proofs_is_handled() {
    for name in ["pending.ots", "bitcoin.ots", "both.ots"] {
        let full = vector(name);
        for cut in 0..full.len() {
            assert!(inspect(&full[..cut]).is_err(), "{name} cut at {cut}");
        }
        for at in 0..full.len() {
            let mut damaged = full.clone();
            damaged[at] ^= 0xff;
            // Must not panic; the outcome (error, or a proof reading differently) is free.
            let _ = inspect(&damaged);
        }
    }
}

#[test]
fn text_and_empty_input_are_not_receipts() {
    for bytes in [
        &b""[..],
        b"hello",
        b"0",
        &[0x30],
        &[0x30, 0x80],
        &[0xff; 64],
    ] {
        assert!(inspect(bytes).is_err(), "{bytes:?}");
    }
}

/// Red lines 12 and 13: Nancy does not open network connections. `cargo deny` bans the HTTP
/// crates; this checks the receipt code itself says nothing that would.
#[test]
fn the_receipt_code_has_no_network_in_it() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/receipt");
    let mut checked = 0;
    for item in std::fs::read_dir(dir).unwrap() {
        let path = item.unwrap().path();
        if path.extension().is_some_and(|ext| ext == "rs") {
            let source = std::fs::read_to_string(&path).unwrap();
            // Strip comments, which explain what the code does not do.
            let code: String = source
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect::<Vec<_>>()
                .join("\n");
            for word in [
                "std::net",
                "TcpStream",
                "UdpSocket",
                "reqwest",
                "hyper",
                "ureq",
                "curl::",
                "http://",
                "https://",
            ] {
                // Test data may contain an address in a string; the code itself may not.
                let in_tests = code.split("#[cfg(test)]").next().unwrap_or("");
                assert!(
                    !in_tests.contains(word),
                    "{} mentions `{word}` outside its tests",
                    path.display()
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 9, "{checked}");
}
