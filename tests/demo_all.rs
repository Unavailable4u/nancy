// SPDX-License-Identifier: AGPL-3.0-or-later
//! `examples/demo_all.sh` end to end (Patch 10): the one-command demo that the README and the LOI
//! evidence point at. Synthetic data only.

use std::process::{Command, Output};

fn have(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

fn demo(envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new("bash");
    cmd.arg("examples/demo_all.sh")
        .env("NANCY", env!("CARGO_BIN_EXE_nancy"));
    for (key, value) in envs {
        cmd.env(key, value);
    }
    cmd.output().unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

#[test]
fn the_one_command_demo_passes_and_says_what_it_ran() {
    if !have("bash") {
        eprintln!("skipped: bash is not installed");
        return;
    }
    let out = demo(&[]);
    let stdout = text(&out.stdout);
    assert!(out.status.success(), "{stdout}\n{}", text(&out.stderr));
    assert!(
        stdout.lines().last().unwrap().starts_with("PASS: "),
        "{stdout}"
    );
    // One line per step, none of them failed.
    assert!(!stdout.contains(" FAIL "), "{stdout}");
    for step in [
        "taxonomy validate",
        "cases validate",
        "cases summary",
        "taxonomy build",
        "ledger demo",
        "shred demo",
        "deletion evidence",
        "lifecycle demo",
        "promotion demo",
        "receipt and anchor",
        "regime map",
        "aggregates",
    ] {
        assert!(stdout.contains(step), "no line for '{step}':\n{stdout}");
    }
}

#[test]
fn the_demo_fails_when_it_takes_longer_than_its_budget() {
    if !have("bash") {
        eprintln!("skipped: bash is not installed");
        return;
    }
    let out = demo(&[("NANCY_DEMO_BUDGET_SECS", "-1")]);
    assert!(!out.status.success(), "a negative budget cannot be met");
    assert!(
        text(&out.stderr).contains("over the budget"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn the_demo_fails_loudly_when_the_binary_is_not_nancy() {
    if !have("bash") {
        eprintln!("skipped: bash is not installed");
        return;
    }
    let out = Command::new("bash")
        .arg("examples/demo_all.sh")
        .env("NANCY", "/nonexistent/nancy")
        .output()
        .unwrap();
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("FAIL"), "{}", text(&out.stderr));
}
