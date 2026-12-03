// SPDX-License-Identifier: AGPL-3.0-or-later
//! What `nancy regime ...` does, apart from reading the command line (Patch 17, ADR-0013).

use std::path::Path;
use std::process::ExitCode;

use super::build::{self, BuildError};
use super::validate::validate_path;

/// `nancy regime validate`: check the map. Exit code 1 on any problem.
pub fn validate(dir: &Path, taxonomy: &Path) -> ExitCode {
    let report = validate_path(dir, taxonomy);
    if !report.is_ok() {
        for issue in &report.issues {
            eprintln!("problem: {issue}");
        }
        eprintln!(
            "{} problem(s) in the regime map at {}",
            report.issues.len(),
            dir.display()
        );
        return ExitCode::from(1);
    }
    let c = report.counts();
    println!(
        "regime map at {}: {} instruments, {} timeline events, {} coverage rows: no problems found",
        dir.display(),
        c.instruments,
        c.events,
        c.rows
    );
    println!(
        "reviewed by a lawyer: {} of {} rows (instruments {}/{}, events {}/{}, coverage {}/{}); only reviewed rows are published",
        c.reviewed(),
        c.total(),
        c.instruments_reviewed,
        c.instruments,
        c.events_reviewed,
        c.events,
        c.rows_reviewed,
        c.rows
    );
    for note in &report.notes {
        println!("note: {note}");
    }
    for item in &report.todo {
        println!("todo: {item}");
    }
    ExitCode::SUCCESS
}

/// `nancy regime build`: write the machine-readable file and the two pages.
pub fn build(dir: &Path, taxonomy: &Path, out: &Path, include_unreviewed: bool) -> ExitCode {
    match build::build(dir, taxonomy, out, include_unreviewed) {
        Ok(built) => {
            println!(
                "regime map at {}: wrote {} files to {}",
                dir.display(),
                built.files.len(),
                out.display()
            );
            for file in &built.files {
                println!("  {file}");
            }
            if built.draft {
                println!(
                    "DRAFT: {} rows included, reviewed or not. Not for publication: rows no lawyer has reviewed are in these files.",
                    built.included.total()
                );
            } else {
                println!(
                    "published: {} rows reviewed by a lawyer; withheld: {} rows not yet reviewed",
                    built.included.total(),
                    built.withheld
                );
                if built.included.total() == 0 {
                    println!("Nothing is published yet: no row has been reviewed (red line 8).");
                }
            }
            ExitCode::SUCCESS
        }
        Err(BuildError::Issues(issues)) => {
            for issue in &issues {
                eprintln!("problem: {issue}");
            }
            eprintln!("error: the regime map does not validate; nothing was written");
            ExitCode::from(1)
        }
        Err(BuildError::Io(message)) => {
            eprintln!("error: {message}");
            ExitCode::from(1)
        }
    }
}
