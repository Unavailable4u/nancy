// SPDX-License-Identifier: AGPL-3.0-or-later
use std::process::ExitCode;

fn main() -> ExitCode {
    nancy::cli::run(std::env::args_os())
}
