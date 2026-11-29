// SPDX-License-Identifier: AGPL-3.0-or-later
//! End-to-end tests: run the compiled `nancy` binary, as a user would.

use std::process::Command;

fn nancy() -> Command {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
}

#[test]
fn version_prints_crate_version() {
    let out = nancy().arg("version").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains(nancy::VERSION));
}

#[test]
fn doctor_reports_ok() {
    let out = nancy().arg("doctor").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(stdout.contains("nancy"));
    assert!(stdout.contains("(ok)"));
}

#[test]
fn no_args_shows_help_and_fails() {
    let out = nancy().output().unwrap();
    assert!(!out.status.success());
    let text =
        String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("Usage"));
}

#[test]
fn unknown_command_fails() {
    let out = nancy().arg("nope").output().unwrap();
    assert!(!out.status.success());
}
