use std::process::ExitCode;

fn main() -> ExitCode {
    nancy::cli::run(std::env::args_os())
}
