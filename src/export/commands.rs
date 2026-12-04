// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy export ...`. Nothing here sends anything anywhere.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{json, Value};

use super::approval::{self, Approval};
use super::record::{digest, validate_record, Exporter};
use crate::ledger::{ActorRole, Ledger};

/// The formats that can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Oecd,
    Iso25870,
}

impl std::str::FromStr for ExportFormat {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        match text {
            "oecd" => Ok(ExportFormat::Oecd),
            "iso-25870" => Ok(ExportFormat::Iso25870),
            _ => Err("the formats are `oecd` and `iso-25870`".to_string()),
        }
    }
}

/// Where the inputs are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inputs {
    pub taxonomy: PathBuf,
    pub cases: PathBuf,
    pub export: PathBuf,
    pub format: ExportFormat,
}

const ISO_REFUSAL: &str = "no ISO/IEC 25870 export: the standard is not published, so there is no \
    element list to export to and no alignment is claimed (taxonomy/v0/crosswalk/iso-25870.yaml)";

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {message}");
    ExitCode::from(1)
}

fn load(inputs: &Inputs) -> Result<Exporter, ExitCode> {
    if inputs.format == ExportFormat::Iso25870 {
        return Err(fail(ISO_REFUSAL));
    }
    Exporter::load(&inputs.taxonomy, &inputs.cases, &inputs.export).map_err(|problems| {
        for problem in problems {
            eprintln!("error: {problem}");
        }
        ExitCode::from(1)
    })
}

fn build(exporter: &Exporter, case: &str) -> Result<(Value, String), ExitCode> {
    let record = exporter.build(case).map_err(|problems| {
        eprintln!("export of `{case}` is blocked:");
        for problem in problems {
            eprintln!("  {problem}");
        }
        ExitCode::from(1)
    })?;
    let sha256 = digest(&record).map_err(fail)?;
    Ok((record, sha256))
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

/// Write a file that must not exist yet.
fn write_new(path: &Path, text: &str) -> Result<(), String> {
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .map_err(|err| format!("cannot write {}: {err}", path.display()))
}

/// Say for every case (or one) whether it can be exported. Exit 1 if any is blocked.
pub fn check(inputs: &Inputs, case: Option<&str>) -> ExitCode {
    let exporter = match load(inputs) {
        Ok(exporter) => exporter,
        Err(code) => return code,
    };
    let slugs: Vec<String> = match case {
        Some(case) => vec![case.to_string()],
        None => exporter.slugs().map(str::to_string).collect(),
    };
    let mut blocked = 0;
    for slug in &slugs {
        match exporter.build(slug).map(|record| digest(&record)) {
            Ok(Ok(sha256)) => println!("{slug}: ready for review, sha256 {sha256}"),
            Ok(Err(problem)) => {
                blocked += 1;
                println!("{slug}: BLOCKED\n  {problem}");
            }
            Err(problems) => {
                blocked += 1;
                println!("{slug}: BLOCKED");
                for problem in problems {
                    println!("  {problem}");
                }
            }
        }
    }
    println!(
        "{} of {} ready. Ready means the record fits the local field list, not that it is \
         approved or right.",
        slugs.len() - blocked,
        slugs.len()
    );
    if blocked == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

/// Print the draft a person has to read before approving.
pub fn preview(inputs: &Inputs, case: &str) -> ExitCode {
    let (record, sha256) = match load(inputs).and_then(|exporter| build(&exporter, case)) {
        Ok(built) => built,
        Err(code) => return code,
    };
    print!(
        "{}",
        pretty(&json!({ "DRAFT": "not approved, do not submit", "record": record }))
    );
    eprintln!("DRAFT, not approved. Read all of it. To approve exactly this record, pass:");
    eprintln!("  --digest {sha256}");
    ExitCode::SUCCESS
}

/// Record a person's approval of the record with this digest.
pub fn approve(
    inputs: &Inputs,
    case: &str,
    ledger: &Path,
    role: ActorRole,
    approved_digest: &str,
    out: &Path,
) -> ExitCode {
    let (_, sha256) = match load(inputs).and_then(|exporter| build(&exporter, case)) {
        Ok(built) => built,
        Err(code) => return code,
    };
    if sha256 != approved_digest {
        return fail(
            "the digest is not that of the record as it is now: run `nancy export preview`, read \
             the record and pass the digest it prints. Nothing was written.",
        );
    }
    if out.exists() {
        return fail(format!(
            "{} already exists. Nothing was written.",
            out.display()
        ));
    }
    let approval = match approval::approve(&Ledger::open(ledger), case, &sha256, role) {
        Ok(approval) => approval,
        Err(err) => return fail(err),
    };
    let text = match serde_json::to_value(&approval) {
        Ok(value) => pretty(&value),
        Err(err) => return fail(err),
    };
    if let Err(err) = write_new(out, &text) {
        return fail(format!(
            "{err}. Ledger entry {} was appended but has no approval file; approve again.",
            approval.ledger_seq
        ));
    }
    println!(
        "approved `{case}` as {role}: ledger seq {}, approval written to {}",
        approval.ledger_seq,
        out.display()
    );
    ExitCode::SUCCESS
}

/// Write the final record, only if the ledger backs an approval of exactly this record.
pub fn write(inputs: &Inputs, case: &str, ledger: &Path, approval: &Path, out: &Path) -> ExitCode {
    let (record, sha256) = match load(inputs).and_then(|exporter| build(&exporter, case)) {
        Ok(built) => built,
        Err(code) => return code,
    };
    let approval: Approval = match fs::read(approval)
        .map_err(|err| err.to_string())
        .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|err| err.to_string()))
    {
        Ok(approval) => approval,
        Err(err) => return fail(format!("cannot read the approval: {err}")),
    };
    let entry = match approval::verify(&Ledger::open(ledger), &approval, case, &sha256) {
        Ok(entry) => entry,
        Err(err) => return fail(format!("{err}. Nothing was written.")),
    };
    let output = json!({
        "record": record,
        "approval": {
            "approver_role": approval.approver_role,
            "ledger_seq": entry.seq,
            "ledger_time": entry.ts.to_string(),
            "record_sha256": sha256,
        },
    });
    if let Err(err) = write_new(out, &pretty(&output)) {
        return fail(err);
    }
    println!(
        "wrote {}. Nancy has not sent it anywhere; sending it is a person's decision.",
        out.display()
    );
    ExitCode::SUCCESS
}

/// Check an exported file against the local field list. Does not check the approval.
pub fn validate(inputs: &Inputs, file: &Path) -> ExitCode {
    let exporter = match load(inputs) {
        Ok(exporter) => exporter,
        Err(code) => return code,
    };
    let value: Value = match fs::read(file)
        .map_err(|err| err.to_string())
        .and_then(|bytes| serde_json::from_slice(&bytes).map_err(|err| err.to_string()))
    {
        Ok(value) => value,
        Err(err) => return fail(format!("cannot read {}: {err}", file.display())),
    };
    let record = value.get("record").unwrap_or(&value);
    let problems = validate_record(record, &exporter.list);
    if problems.is_empty() {
        println!(
            "{}: fits the local copy of the field list. The approval was not checked.",
            file.display()
        );
        return ExitCode::SUCCESS;
    }
    for problem in problems {
        eprintln!("error: {problem}");
    }
    ExitCode::from(1)
}
