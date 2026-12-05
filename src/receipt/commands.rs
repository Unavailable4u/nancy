// SPDX-License-Identifier: AGPL-3.0-or-later
//! What `nancy receipt ...`, `nancy ledger anchor` and the anchor part of `nancy ledger verify`
//! do, apart from reading the command line (Patch 14, ADR-0010).
//!
//! Every function here prints for a person and returns an exit code: 0 for success, 1 for
//! anything that is not. None of them opens a network connection.

use std::fmt::Write as _;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use super::anchor::{self, anchors_dir_for, State};
use super::external::{verify_tsa_token, ExternalError, TsaTrust};
use super::hash::hash_file;
use super::statement::Subject;
use super::{inspect, inspect_as, read_proof_file, write_new_private, Method, Proof};
use crate::ledger::{Entry, Hex32, Ledger, StoreError};

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {message}");
    ExitCode::from(1)
}

fn ledger_failure(err: &StoreError) -> ExitCode {
    fail(err)
}

/// A path as one shell word, so a command printed for a person can be pasted as it is.
fn sh(path: &Path) -> String {
    let text = path.to_string_lossy();
    let plain = !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_./:@%+=,-".contains(&b))
        && !text.starts_with('-');
    if plain {
        text.into_owned()
    } else {
        format!("'{}'", text.replace('\'', "'\\''"))
    }
}

// ---------------------------------------------------------------------------------------------
// nancy receipt hash
// ---------------------------------------------------------------------------------------------

/// Print the SHA-256 of a file (or standard input, for `-`), reading it in pieces. The file is
/// not copied, stored or modified, and its name is not printed or recorded anywhere.
pub fn receipt_hash(file: &Path) -> ExitCode {
    match hash_file(file) {
        Ok(hashed) => {
            println!("{}", hashed.hash);
            eprintln!(
                "{} bytes read; the file was not copied or stored, and its name is not recorded",
                hashed.len
            );
            ExitCode::SUCCESS
        }
        Err(err) => fail(format_args!("could not hash the file: {err}")),
    }
}

// ---------------------------------------------------------------------------------------------
// nancy receipt stamp
// ---------------------------------------------------------------------------------------------

/// What a receipt says, in words, for the person who is about to rely on it.
fn describe(proof: &Proof) -> String {
    let mut text = String::new();
    match proof {
        Proof::Tsa(info) => {
            let _ = writeln!(
                text,
                "states:    this hash existed by {} (as written by the time-stamp authority)",
                info.gen_time
            );
            if info.granted_with_modifications {
                let _ = writeln!(
                    text,
                    "           the authority granted the request \"with modifications\"; read the \
                     token with `openssl ts -reply -in RECEIPT -text`"
                );
            }
        }
        Proof::Ots(info) if info.is_complete() => {
            let heights: Vec<String> = info.bitcoin_heights.iter().map(u64::to_string).collect();
            let _ = writeln!(
                text,
                "states:    committed to Bitcoin block {} (listed in the proof; not checked \
                 against the chain)",
                heights.join(", ")
            );
        }
        Proof::Ots(info) => {
            let _ = writeln!(
                text,
                "states:    PENDING: no time is established yet. {} promised to commit this hash \
                 to Bitcoin",
                info.pending_calendars.join(", ")
            );
            let _ = writeln!(
                text,
                "           in a few hours run `ots upgrade` on the proof, and keep the upgraded \
                 file"
            );
        }
    }
    text
}

/// Step one: write the request for a time-stamp authority, or say how to use `ots`. Step two
/// (`response` given): check the answer covers `hash`, and keep it as the receipt at `out`.
pub fn receipt_stamp(
    hash: &Hex32,
    method: Method,
    request_out: Option<&Path>,
    response: Option<&Path>,
    out: Option<&Path>,
) -> ExitCode {
    if let Some(response) = response {
        let Some(out) = out else {
            return fail("--response needs --out, the file to keep the receipt in");
        };
        return stamp_import(hash, method, response, out);
    }
    if out.is_some() {
        return fail("--out is for keeping a receipt: give --response as well");
    }
    match method {
        Method::Tsa => {
            let default = PathBuf::from(format!("{}.tsq", &hash.to_string()[..16]));
            let path = request_out.unwrap_or(&default);
            if let Err(err) = write_new_private(path, &super::tsa::build_request(hash)) {
                return fail(format_args!(
                    "could not write the request to {}: {err}",
                    path.display()
                ));
            }
            println!("wrote the time-stamp request to {}", path.display());
            println!("It holds this hash and nothing else: {hash}");
            println!();
            println!("Nancy sends nothing. Send the request to a time-stamp authority you chose:");
            println!(
                "  curl -sS -H 'Content-Type: application/timestamp-query' \\\n       \
                 --data-binary @{} \"$AUTHORITY_URL\" -o answer.tsr",
                sh(path)
            );
            println!("then keep the answer as your receipt:");
            println!(
                "  nancy receipt stamp {hash} --method tsa --response answer.tsr --out receipt.tsr"
            );
            ExitCode::SUCCESS
        }
        Method::Ots => {
            if request_out.is_some() {
                return fail(
                    "--request-out is for --method tsa: OpenTimestamps needs no request file",
                );
            }
            println!(
                "The OpenTimestamps client stamps a file, not a bare hash. Run it on the file"
            );
            println!("itself; it sends the calendar servers only the file's SHA-256:");
            println!("  ots stamp FILE            (writes FILE.ots)");
            println!("then keep the proof as your receipt:");
            println!(
                "  nancy receipt stamp {hash} --method ots --response FILE.ots --out receipt.ots"
            );
            println!();
            println!("A new proof is PENDING until Bitcoin has it, usually within hours. Then run");
            println!("`ots upgrade FILE.ots` and keep the upgraded file.");
            ExitCode::SUCCESS
        }
    }
}

fn stamp_import(hash: &Hex32, method: Method, response: &Path, out: &Path) -> ExitCode {
    let bytes = match read_proof_file(response) {
        Ok(bytes) => bytes,
        Err(err) => return fail(format_args!("could not read the response: {err}")),
    };
    let proof = match inspect_as(method, &bytes) {
        Ok(proof) => proof,
        Err(err) => return fail(err),
    };
    if proof.digest() != *hash {
        return fail(format_args!(
            "this receipt is for another hash: it covers {}, not {hash}; nothing was written",
            proof.digest()
        ));
    }
    match write_new_private(out, &bytes) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
            return fail(format_args!(
                "{} already exists; Nancy does not overwrite a receipt",
                out.display()
            ));
        }
        Err(err) => return fail(format_args!("could not write {}: {err}", out.display())),
    }
    println!("receipt kept at {}", out.display());
    println!("kind:      {} for {hash}", method.describe());
    print!("{}", describe(&proof));
    println!("Nancy has read this receipt but has not checked the authority's signature or the");
    println!(
        "Bitcoin chain. See `nancy receipt verify --help` and docs/guides/evidence-receipts.md."
    );
    ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------------------------
// nancy receipt verify
// ---------------------------------------------------------------------------------------------

/// Check that `receipt` was issued for exactly the bytes of `file`. With a trust root, also check
/// the time-stamp signature with `openssl`.
pub fn receipt_verify(
    receipt: &Path,
    file: &Path,
    ca_file: Option<&Path>,
    untrusted: Option<&Path>,
) -> ExitCode {
    let bytes = match read_proof_file(receipt) {
        Ok(bytes) => bytes,
        Err(err) => return fail(format_args!("could not read the receipt: {err}")),
    };
    let proof = match inspect(&bytes) {
        Ok(proof) => proof,
        Err(err) => return fail(err),
    };
    if ca_file.is_some() && proof.method() != Method::Tsa {
        return fail(
            "--ca-file checks a time-stamp token's signature. An OpenTimestamps proof is checked \
             with `ots verify`, which needs a Bitcoin node (see docs/guides/evidence-receipts.md)",
        );
    }
    let hashed = match hash_file(file) {
        Ok(hashed) => hashed,
        Err(err) => return fail(format_args!("could not hash the file: {err}")),
    };
    if hashed.hash != proof.digest() {
        eprintln!(
            "error: MISMATCH: this receipt was not issued for this file. The receipt covers {}; the \
             file hashes to {}",
            proof.digest(),
            hashed.hash
        );
        eprintln!("(either this is another file, or the file has changed since it was stamped)");
        return ExitCode::from(1);
    }

    println!("receipt:   {}", proof.method().describe());
    println!("covers:    {}", proof.digest());
    println!("the file:  {} ({} bytes)", hashed.hash, hashed.len);
    println!("result:    MATCH: the receipt was issued for a file with exactly this hash");
    print!("{}", describe(&proof));

    let mut checked = false;
    if let (Some(ca_file), Proof::Tsa(_)) = (ca_file, &proof) {
        let trust = TsaTrust {
            ca_file: ca_file.to_path_buf(),
            untrusted: untrusted.map(Path::to_path_buf),
        };
        match verify_tsa_token(&trust, &proof.digest(), receipt) {
            Ok(()) => {
                checked = true;
                println!(
                    "signature: OK: openssl accepts the token under {}",
                    ca_file.display()
                );
            }
            Err(ExternalError::Rejected { reason }) => {
                eprintln!(
                    "error: SIGNATURE NOT VALID: openssl does not accept this token: {reason}"
                );
                return ExitCode::from(1);
            }
            Err(err) => return fail(err),
        }
    }
    if !checked {
        match &proof {
            Proof::Tsa(_) => println!(
                "signature: NOT CHECKED. Add --ca-file with the authority's certificate, or run:\n           \
                 openssl ts -verify -data FILE -in RECEIPT -CAfile CA.crt"
            ),
            Proof::Ots(_) => println!(
                "chain:     NOT CHECKED. Run (needs a Bitcoin node):\n           \
                 ots verify -f FILE RECEIPT"
            ),
        }
    }
    println!(
        "This shows that a file with exactly this hash existed by the time above. It does not \
         show who made the file, that what it says is true, or that this was the first copy."
    );
    ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------------------------
// nancy ledger anchor
// ---------------------------------------------------------------------------------------------

/// Anchor the head of a ledger. Without `proof`: write the statement (and the request) and say
/// how to get it stamped. With `proof`: check it covers an entry of this ledger and store it.
pub fn ledger_anchor(
    path: &Path,
    method: Method,
    anchors: Option<&Path>,
    proof: Option<&Path>,
) -> ExitCode {
    let entries = match Ledger::open(path).entries() {
        Ok(entries) => entries,
        Err(err) => return ledger_failure(&err),
    };
    let dir = anchors.map_or_else(|| anchors_dir_for(path), Path::to_path_buf);
    let Some(head) = entries.last() else {
        return fail("the ledger has no entries");
    };
    match proof {
        None => anchor_prepare(path, &dir, method, head),
        Some(proof) => anchor_store(path, &dir, method, proof, &entries),
    }
}

fn anchor_prepare(ledger: &Path, dir: &Path, method: Method, head: &Entry) -> ExitCode {
    let subject = Subject {
        seq: head.seq,
        entry_hash: head.entry_hash,
    };
    let prepared = match anchor::prepare(dir, &subject, method) {
        Ok(prepared) => prepared,
        Err(err) => return fail(err),
    };
    println!(
        "anchoring the head of {}: seq {} entry_hash {}",
        ledger.display(),
        subject.seq,
        subject.entry_hash
    );
    println!("statement: {}", prepared.statement_path.display());
    println!("           three lines naming the head. Its SHA-256 is the only thing stamped:");
    println!("           {}", prepared.statement_hash);
    println!();
    println!("Nancy sends nothing. Get the statement stamped by an outside party:");
    match (method, &prepared.request_path) {
        (Method::Tsa, Some(request)) => {
            println!(
                "  curl -sS -H 'Content-Type: application/timestamp-query' \\\n       \
                 --data-binary @{} \"$AUTHORITY_URL\" -o answer.tsr",
                sh(request)
            );
            println!("(set AUTHORITY_URL to the address of the time-stamp authority you chose)");
            println!("then store the answer:");
            println!(
                "  nancy ledger anchor {} --method tsa --proof answer.tsr",
                sh(ledger)
            );
        }
        _ => {
            println!("  ots stamp {}", sh(&prepared.statement_path));
            println!("then store the proof it wrote:");
            println!(
                "  nancy ledger anchor {} --method ots --proof {}.ots",
                sh(ledger),
                sh(&prepared.statement_path)
            );
            println!("A new proof is PENDING until Bitcoin has it. After a few hours run");
            println!(
                "`ots upgrade {}.ots` and store the upgraded file the same way.",
                sh(&prepared.statement_path)
            );
        }
    }
    ExitCode::SUCCESS
}

fn anchor_store(
    ledger: &Path,
    dir: &Path,
    method: Method,
    proof: &Path,
    entries: &[Entry],
) -> ExitCode {
    let bytes = match read_proof_file(proof) {
        Ok(bytes) => bytes,
        Err(err) => return fail(format_args!("could not read the proof: {err}")),
    };
    let stored = match anchor::store(dir, entries, method, &bytes) {
        Ok(stored) => stored,
        Err(err) => return fail(err),
    };
    let subject = stored.anchor.subject;
    let last = entries.last().map_or(0, |entry| entry.seq);
    println!(
        "{} anchor of seq {} (entry_hash {}) in {}",
        if stored.already_there {
            "already stored:"
        } else {
            "stored:"
        },
        subject.seq,
        subject.entry_hash,
        dir.display()
    );
    println!("kind:      {}", method.describe());
    print!("{}", describe(&stored.proof));
    if last > subject.seq {
        println!(
            "{} entries of {} come after seq {} and are not covered until the next anchor",
            last - subject.seq,
            ledger.display(),
            subject.seq
        );
    }
    println!("Nancy has not checked the authority's signature or the Bitcoin chain. To check a");
    println!("time-stamp token, run `nancy ledger verify --ca-file CA.crt`; see docs/guides/ledger-anchoring.md.");
    ExitCode::SUCCESS
}

// ---------------------------------------------------------------------------------------------
// nancy ledger verify: the anchor part
// ---------------------------------------------------------------------------------------------

/// What the anchor part of `ledger verify` found.
pub enum AnchorOutcome {
    /// No anchor folder next to the ledger. Nothing was checked.
    NoFolder(PathBuf),
    /// Every anchor passed. `latest` is the highest anchored `seq`; when a trust root was given,
    /// the highest whose time-stamp signature was checked against it.
    Passed { latest: u64 },
    /// At least one anchor failed, and was printed.
    Failed,
}

/// Check the anchors of `ledger` against `entries` and print the result. `explicit` is a folder
/// named on the command line, and `trust` a certificate authority file. Either one means the
/// person asked for a check, so having nothing to check is then an error. With neither, a missing
/// default folder is only a note.
pub fn verify_anchors(
    ledger: &Path,
    explicit: Option<&Path>,
    trust: Option<&TsaTrust>,
    entries: &[Entry],
) -> Result<AnchorOutcome, ExitCode> {
    let dir = explicit.map_or_else(|| anchors_dir_for(ledger), Path::to_path_buf);
    let report = match anchor::check(entries, &dir, trust) {
        Ok(report) => report,
        Err(err) => {
            return Err(fail(format_args!(
                "could not read the anchor folder {}: {err}",
                dir.display()
            )));
        }
    };
    // A check that was asked for and found nothing to check is not a pass.
    let asked = explicit.is_some() || trust.is_some();
    let nothing = || {
        fail(format_args!(
            "there are no anchors in {}, so nothing was checked{}",
            dir.display(),
            if trust.is_some() {
                " and no signature was verified"
            } else {
                ""
            }
        ))
    };
    if !report.folder_found {
        if explicit.is_some() {
            return Err(fail(format_args!(
                "the anchor folder {} does not exist",
                dir.display()
            )));
        }
        if asked {
            return Err(nothing());
        }
        return Ok(AnchorOutcome::NoFolder(dir));
    }
    if !report.is_ok() {
        for finding in &report.problems {
            eprintln!("error: anchor {}: {}", finding.record, finding.problem);
        }
        eprintln!(
            "{} of {} anchors in {} do not hold ({} do)",
            report.problems.len(),
            report.problems.len() + report.good.len(),
            report.dir.display(),
            report.good.len()
        );
        return Ok(AnchorOutcome::Failed);
    }
    let Some(latest) = report.latest_anchored() else {
        // A folder with no records: the same as none, said differently.
        if asked {
            return Err(nothing());
        }
        return Ok(AnchorOutcome::NoFolder(dir));
    };
    let latest_seq = latest.subject.seq;
    let by_method = |method: Method| report.good.iter().filter(|g| g.method == method).count();
    println!(
        "anchors: {} in {} ({} time-stamp, {} OpenTimestamps), every anchored entry is in the chain",
        report.good.len(),
        report.dir.display(),
        by_method(Method::Tsa),
        by_method(Method::Ots)
    );
    let stated = match &latest.state {
        State::Token { stated } => format!("stated {stated}"),
        State::Bitcoin { heights } => format!(
            "Bitcoin block {}",
            heights
                .iter()
                .map(u64::to_string)
                .collect::<Vec<_>>()
                .join(", ")
        ),
        State::Pending { .. } => "pending: no time established yet".to_string(),
    };
    println!(
        "latest anchor: seq {latest_seq} ({}, {stated})",
        latest.method
    );
    if report.pending() > 0 {
        println!(
            "{} OpenTimestamps anchors are still pending; run `ots upgrade` on them and store the \
             upgraded proofs",
            report.pending()
        );
    }
    if report.unchecked() > 0 {
        println!(
            "signatures not checked for {} anchors. Anyone who can rewrite the ledger can also \
             replace this folder: check time-stamp tokens with --ca-file, OpenTimestamps proofs \
             with `ots verify`, or compare with a copy of the folder kept elsewhere (--anchors)",
            report.unchecked()
        );
    }
    if trust.is_none() {
        return Ok(AnchorOutcome::Passed { latest: latest_seq });
    }
    // Only a checked signature counts when a trust root was given. Anyone can write an
    // OpenTimestamps proof that agrees with a rewritten ledger, and Nancy does not check those
    // against Bitcoin.
    match report.latest_signature_checked() {
        Some(seq) => Ok(AnchorOutcome::Passed { latest: seq }),
        None => Err(fail(format_args!(
            "--ca-file was given, but no time-stamp token is among the anchors in {}, so no \
             signature was checked (Nancy does not check OpenTimestamps proofs; use `ots verify`)",
            dir.display()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_printed_path_is_one_shell_word() {
        assert_eq!(sh(Path::new("a/b.tsq")), "a/b.tsq");
        assert_eq!(sh(Path::new("with space")), "'with space'");
        assert_eq!(sh(Path::new("it's")), "'it'\\''s'");
        assert_eq!(sh(Path::new("-rf")), "'-rf'");
        assert_eq!(sh(Path::new("a;b")), "'a;b'");
        assert_eq!(sh(Path::new("$(x)")), "'$(x)'");
        assert_eq!(sh(Path::new("")), "''");
    }
}
