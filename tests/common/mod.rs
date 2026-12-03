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

// ---------------------------------------------------------------------------------------------
// Receipts and anchors (Patch 14)
// ---------------------------------------------------------------------------------------------

/// A receipt test vector (`tests/vectors/receipts/NAME.hex`) as bytes.
pub fn vector(name: &str) -> Vec<u8> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors/receipts")
        .join(format!("{name}.hex"));
    let text = std::fs::read_to_string(path).unwrap();
    let text = text.trim();
    (0..text.len() / 2)
        .map(|i| u8::from_str_radix(&text[2 * i..2 * i + 2], 16).unwrap())
        .collect()
}

/// The path of a plain-text receipt vector (a file or a certificate).
pub fn vector_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/vectors/receipts")
        .join(name)
}

/// SHA-256 of the receipt vector file `evidence.txt`.
pub const EVIDENCE_SHA256: &str =
    "94123a0c616ed331745495394a1afa057c6e7147871198b71cf56f00c154fcb4";

/// Is `program` installed? Tests that need one skip themselves when it is not.
pub fn have(program: &str) -> bool {
    std::process::Command::new(program)
        .arg("version")
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok()
}

/// An RFC 3161 response with the right structure for `digest` and `time` (`YYYYMMDDHHMMSSZ`),
/// and **no signature at all**. Nancy reads the structure and does not check signatures, so this
/// stands in for a real one wherever a test is about anchors and not about authorities.
pub fn crafted_tsa_response(digest: &Hex32, time: &str) -> Vec<u8> {
    use nancy::receipt::der::*;
    let sha256 = [0x60, 0x86, 0x48, 0x01, 0x65, 0x03, 0x04, 0x02, 0x01];
    let imprint = encode(
        SEQUENCE,
        &[
            encode(
                SEQUENCE,
                &[encode(OBJECT_IDENTIFIER, &sha256), encode(NULL, &[])].concat(),
            ),
            encode(OCTET_STRING, digest.as_bytes()),
        ]
        .concat(),
    );
    let tst_info = encode(
        SEQUENCE,
        &[
            encode(INTEGER, &[1]),
            encode(OBJECT_IDENTIFIER, &[0x2a, 0x03, 0x04, 0x01]),
            imprint,
            encode(INTEGER, &[2]),
            encode(GENERALIZED_TIME, time.as_bytes()),
        ]
        .concat(),
    );
    let tst_oid = [
        0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x09, 0x10, 0x01, 0x04,
    ];
    let signed_data = encode(
        SEQUENCE,
        &[
            encode(INTEGER, &[3]),
            encode(SET, &[]),
            encode(
                SEQUENCE,
                &[
                    encode(OBJECT_IDENTIFIER, &tst_oid),
                    encode(CONTEXT_0, &encode(OCTET_STRING, &tst_info)),
                ]
                .concat(),
            ),
        ]
        .concat(),
    );
    let sd_oid = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 0x01, 0x07, 0x02];
    let token = encode(
        SEQUENCE,
        &[
            encode(OBJECT_IDENTIFIER, &sd_oid),
            encode(CONTEXT_0, &signed_data),
        ]
        .concat(),
    );
    encode(
        SEQUENCE,
        &[encode(SEQUENCE, &encode(INTEGER, &[0])), token].concat(),
    )
}

/// A well-formed OpenTimestamps proof for `digest` ending in a pending calendar attestation
/// (`height` `None`) or a Bitcoin block attestation (`Some`). It proves nothing: the operations
/// are real but the commitment was never made.
pub fn crafted_ots_proof(digest: &Hex32, height: Option<u64>) -> Vec<u8> {
    let mut out = nancy::receipt::ots::MAGIC.to_vec();
    out.extend([1, 0x08]);
    out.extend(digest.as_bytes());
    out.extend([0xf0, 16]);
    out.extend([0x42; 16]);
    out.push(0x08);
    out.push(0x00);
    match height {
        None => {
            out.extend([0x83, 0xdf, 0xe3, 0x0d, 0x2e, 0xf9, 0x0c, 0x8e]);
            let uri = b"https://calendar.example.invalid";
            out.push(uri.len() as u8 + 1);
            out.push(uri.len() as u8);
            out.extend(uri);
        }
        Some(mut height) => {
            out.extend([0x05, 0x88, 0x96, 0x0d, 0x73, 0xd7, 0x19, 0x01]);
            let mut payload = Vec::new();
            loop {
                let low = (height & 0x7f) as u8;
                height >>= 7;
                if height == 0 {
                    payload.push(low);
                    break;
                }
                payload.push(low | 0x80);
            }
            out.push(payload.len() as u8);
            out.extend(payload);
        }
    }
    out
}

/// A throwaway time-stamp authority made with `openssl` at run time, in a scratch folder that is
/// removed afterwards. Its keys exist only for the test. `None` when `openssl` is not installed.
pub struct LocalTsa {
    dir: tempfile::TempDir,
}

impl LocalTsa {
    pub fn new() -> Option<LocalTsa> {
        if !have("openssl") {
            return None;
        }
        let tsa = LocalTsa { dir: scratch() };
        let d = tsa.dir.path();
        let p = |name: &str| d.join(name);
        let openssl = |args: &[&str]| {
            let out = std::process::Command::new("openssl")
                .args(args)
                .current_dir(d)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "openssl {args:?}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
        };
        openssl(&[
            "ecparam",
            "-name",
            "prime256v1",
            "-genkey",
            "-noout",
            "-out",
            "ca.key",
        ]);
        openssl(&[
            "req",
            "-x509",
            "-new",
            "-key",
            "ca.key",
            "-sha256",
            "-days",
            "36500",
            "-subj",
            "/CN=Nancy test CA (not a real authority)",
            "-out",
            "ca.crt",
        ]);
        openssl(&[
            "ecparam",
            "-name",
            "prime256v1",
            "-genkey",
            "-noout",
            "-out",
            "tsa.key",
        ]);
        openssl(&[
            "req",
            "-new",
            "-key",
            "tsa.key",
            "-subj",
            "/CN=Nancy test TSA (not a real authority)",
            "-out",
            "tsa.csr",
        ]);
        std::fs::write(
            p("ext.cnf"),
            "[v3_tsa]\nbasicConstraints = CA:FALSE\nkeyUsage = critical, digitalSignature\n\
             extendedKeyUsage = critical, timeStamping\n",
        )
        .unwrap();
        openssl(&[
            "x509",
            "-req",
            "-in",
            "tsa.csr",
            "-CA",
            "ca.crt",
            "-CAkey",
            "ca.key",
            "-CAcreateserial",
            "-days",
            "36500",
            "-sha256",
            "-extfile",
            "ext.cnf",
            "-extensions",
            "v3_tsa",
            "-out",
            "tsa.crt",
        ]);
        std::fs::write(p("serial"), "01\n").unwrap();
        std::fs::write(
            p("tsa.cnf"),
            format!(
                "[ tsa ]\ndefault_tsa = t\n[ t ]\ndir = {}\nserial = $dir/serial\n\
                 crypto_device = builtin\nsigner_cert = $dir/tsa.crt\ncerts = $dir/ca.crt\n\
                 signer_key = $dir/tsa.key\nsigner_digest = sha256\ndefault_policy = 1.2.3.4.1\n\
                 digests = sha256\naccuracy = secs:1\nordering = yes\ntsa_name = yes\n\
                 ess_cert_id_chain = no\ness_cert_id_alg = sha256\n",
                d.display()
            ),
        )
        .unwrap();
        Some(tsa)
    }

    /// The authority's certificate authority file, to give to `--ca-file`.
    pub fn ca_file(&self) -> std::path::PathBuf {
        self.dir.path().join("ca.crt")
    }

    /// The `openssl ts` configuration of this authority, for a stand-in `curl` that answers
    /// requests by running `openssl ts -reply -config THIS`.
    pub fn config_file(&self) -> std::path::PathBuf {
        self.dir.path().join("tsa.cnf")
    }

    /// Answer a request file the way a real authority would, writing the response to `out`.
    pub fn answer(&self, request: &std::path::Path, out: &std::path::Path) {
        let result = std::process::Command::new("openssl")
            .args(["ts", "-reply", "-config"])
            .arg(self.dir.path().join("tsa.cnf"))
            .arg("-queryfile")
            .arg(request)
            .arg("-out")
            .arg(out)
            .output()
            .unwrap();
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stderr)
        );
    }
}
