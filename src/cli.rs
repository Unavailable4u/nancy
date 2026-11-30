// SPDX-License-Identifier: AGPL-3.0-or-later
//! Command line entry point. Each patch adds a sub-command group here.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use crate::taxonomy::{self, validate};
use crate::VERSION;

#[derive(Parser, Debug)]
#[command(
    name = "nancy",
    about = "Nancy command line tools.",
    arg_required_else_help = true,
    disable_version_flag = true
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum Command {
    /// Print the Nancy version.
    Version,
    /// Check that the local environment is usable.
    Doctor,
    /// Work with the incident taxonomy.
    Taxonomy(TaxonomyArgs),
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct TaxonomyArgs {
    #[command(subcommand)]
    pub command: TaxonomyCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum TaxonomyCommand {
    /// Check the taxonomy files. Exits with code 1 and lists every problem if any rule fails.
    Validate {
        /// Taxonomy directory (contains axes/, VERSION and CHANGELOG.md).
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        path: PathBuf,
    },
}

/// Parse `args`, run the chosen command and return the process exit code.
pub fn run<I, T>(args: I) -> ExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        // clap prints help or the error itself and tells us which exit code to use.
        Err(err) => {
            let code = err.exit_code();
            let _ = err.print();
            return ExitCode::from(u8::try_from(code).unwrap_or(2));
        }
    };

    match cli.command {
        Command::Version => {
            println!("{VERSION}");
            ExitCode::SUCCESS
        }
        Command::Doctor => {
            println!(
                "nancy {VERSION} on {}/{} (ok)",
                std::env::consts::OS,
                std::env::consts::ARCH
            );
            ExitCode::SUCCESS
        }
        Command::Taxonomy(args) => match args.command {
            TaxonomyCommand::Validate { path } => run_taxonomy_validate(&path),
        },
    }
}

/// Print the validation result. Problems go to stderr, one per line, then a count.
fn run_taxonomy_validate(path: &std::path::Path) -> ExitCode {
    let report = validate::validate_path(path);
    if report.is_ok() {
        let s = &report.summary;
        println!(
            "taxonomy {} at {}: {} axes, {} terms, no problems found",
            s.version.as_deref().unwrap_or("(unknown version)"),
            path.display(),
            s.axes,
            s.terms
        );
        println!(
            "Spanish review: {} pending, {} done; {} open TODO(es-legal) markers; {} deprecated terms",
            s.es_pending, s.es_done, s.es_legal_todos, s.deprecated
        );
        return ExitCode::SUCCESS;
    }
    for issue in &report.issues {
        eprintln!("error: {issue}");
    }
    let count = report.issues.len();
    eprintln!(
        "{count} problem{} found in {}",
        if count == 1 { "" } else { "s" },
        path.display()
    );
    ExitCode::from(1)
}

#[cfg(test)]
mod tests {
    use clap::CommandFactory;

    use super::*;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_version() {
        let cli = Cli::try_parse_from(["nancy", "version"]).unwrap();
        assert_eq!(cli.command, Command::Version);
    }

    #[test]
    fn parses_doctor() {
        let cli = Cli::try_parse_from(["nancy", "doctor"]).unwrap();
        assert_eq!(cli.command, Command::Doctor);
    }

    #[test]
    fn parses_taxonomy_validate_with_default_path() {
        let cli = Cli::try_parse_from(["nancy", "taxonomy", "validate"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Taxonomy(TaxonomyArgs {
                command: TaxonomyCommand::Validate {
                    path: PathBuf::from("taxonomy/v0")
                }
            })
        );
    }

    #[test]
    fn parses_taxonomy_validate_with_path() {
        let cli =
            Cli::try_parse_from(["nancy", "taxonomy", "validate", "--path", "/tmp/t"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Taxonomy(TaxonomyArgs {
                command: TaxonomyCommand::Validate {
                    path: PathBuf::from("/tmp/t")
                }
            })
        );
    }

    #[test]
    fn taxonomy_without_subcommand_is_an_error() {
        assert!(Cli::try_parse_from(["nancy", "taxonomy"]).is_err());
    }

    #[test]
    fn rejects_unknown_command() {
        assert!(Cli::try_parse_from(["nancy", "nope"]).is_err());
    }
}
