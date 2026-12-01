// SPDX-License-Identifier: AGPL-3.0-or-later
//! Command line entry point. Each patch adds a sub-command group here.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use crate::cases::{self, summary as case_summary, validate as case_validate};
use crate::ledger::{ActorRole, CaseId, EventType, Hex32, Ledger, StoreError};
use crate::taxonomy::{self, build, validate};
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
    /// Work with the public case seed set.
    Cases(CasesArgs),
    /// Work with the tamper-evident case ledger.
    Ledger(LedgerArgs),
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct LedgerArgs {
    #[command(subcommand)]
    pub command: LedgerCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum LedgerCommand {
    /// Create a new ledger file holding only its genesis entry. Refuses to overwrite a file.
    Init {
        /// Where to create the ledger (a `.jsonl` file, kept out of git).
        path: PathBuf,
    },
    /// Append one entry. Verifies the whole ledger first and refuses if it does not verify.
    Append {
        /// The ledger file.
        path: PathBuf,
        /// The case, as an opaque random UUID version 4 (see `nancy ledger new-case-id`).
        #[arg(long, value_parser = parse_case_id)]
        case_id: CaseId,
        /// What happened.
        #[arg(long = "event", value_parser = parse_event)]
        event: EventType,
        /// Who acted, as a role and never a name.
        #[arg(long = "role", value_parser = parse_role)]
        role: ActorRole,
        /// The payload commitment: 64 lowercase hex characters (SHA-256). Never the payload.
        #[arg(long = "commitment", value_parser = parse_commitment)]
        commitment: Hex32,
    },
    /// Check every rule of the format. Exits with code 1 and names the first bad entry if any
    /// rule fails. Cannot see entries cut off the end; compare `head` with a copy kept elsewhere.
    Verify {
        /// The ledger file.
        path: PathBuf,
    },
    /// Print the head (last entry): the `seq` and `entry_hash` to publish or anchor. Verifies the
    /// whole ledger first and refuses if it does not verify.
    Head {
        /// The ledger file.
        path: PathBuf,
    },
    /// Print a new random case id (UUID version 4) from the operating system's random source.
    NewCaseId,
}

fn parse_case_id(text: &str) -> Result<CaseId, String> {
    text.parse().map_err(|_| {
        "a case id is a lowercase random UUID version 4, such as \
         9f2c1b7a-3d4e-4a5b-8c6d-7e8f9a0b1c2d (make one with `nancy ledger new-case-id`; \
         never derive it from a receipt or report id)"
            .to_string()
    })
}

fn parse_event(text: &str) -> Result<EventType, String> {
    match text.parse::<EventType>() {
        Ok(event) if event != EventType::LedgerInitialised => Ok(event),
        _ => {
            let names: Vec<&str> = EventType::ALL
                .iter()
                .filter(|event| **event != EventType::LedgerInitialised)
                .map(|event| event.as_str())
                .collect();
            Err(format!(
                "unknown event; expected one of: {}",
                names.join(", ")
            ))
        }
    }
}

fn parse_role(text: &str) -> Result<ActorRole, String> {
    text.parse().map_err(|_| {
        let names: Vec<&str> = ActorRole::ALL.iter().map(|role| role.as_str()).collect();
        format!(
            "unknown role; expected one of: {} (roles, not names)",
            names.join(", ")
        )
    })
}

fn parse_commitment(text: &str) -> Result<Hex32, String> {
    text.parse()
        .map_err(|_| "a commitment is 64 lowercase hex characters (a SHA-256 value)".to_string())
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct CasesArgs {
    #[command(subcommand)]
    pub command: CasesCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum CasesCommand {
    /// Check the case files against the schema rules and the taxonomy. Exits with code 1 and
    /// lists every problem if any rule fails.
    Validate {
        /// Directory with the case files (`*.yaml`).
        #[arg(long, default_value = cases::DEFAULT_PATH)]
        path: PathBuf,
        /// Taxonomy directory the coded values are checked against.
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
    /// Print counts by axis value. Validates first and refuses to count an invalid set.
    Summary {
        /// Directory with the case files (`*.yaml`).
        #[arg(long, default_value = cases::DEFAULT_PATH)]
        path: PathBuf,
        /// Taxonomy directory the coded values are checked against.
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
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
    /// Build the incident schema, the docs, the Uwazi CSVs and the GlobaLeaks questionnaire from
    /// the taxonomy. The same taxonomy always gives the same bytes. Refuses a taxonomy that does
    /// not validate.
    Build {
        /// Taxonomy directory (contains axes/, VERSION and CHANGELOG.md).
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        path: PathBuf,
        /// Where to write the outputs. Existing files are overwritten.
        #[arg(long, default_value = DEFAULT_BUILD_DIR)]
        out: PathBuf,
    },
}

/// Where `nancy taxonomy build` writes by default. The folder is gitignored.
pub const DEFAULT_BUILD_DIR: &str = "build";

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
            TaxonomyCommand::Build { path, out } => run_taxonomy_build(&path, &out),
        },
        Command::Cases(args) => match args.command {
            CasesCommand::Validate { path, taxonomy } => run_cases_validate(&path, &taxonomy),
            CasesCommand::Summary { path, taxonomy } => run_cases_summary(&path, &taxonomy),
        },
        Command::Ledger(args) => run_ledger(args.command),
    }
}

fn run_ledger(command: LedgerCommand) -> ExitCode {
    match command {
        LedgerCommand::Init { path } => run_ledger_init(&path),
        LedgerCommand::Append {
            path,
            case_id,
            event,
            role,
            commitment,
        } => run_ledger_append(&path, case_id, event, role, commitment),
        LedgerCommand::Verify { path } => run_ledger_verify(&path),
        LedgerCommand::Head { path } => run_ledger_head(&path),
        LedgerCommand::NewCaseId => match CaseId::random() {
            Ok(id) => {
                println!("{id}");
                ExitCode::SUCCESS
            }
            Err(_) => ledger_failure(&StoreError::RandomUnavailable),
        },
    }
}

fn ledger_failure(err: &StoreError) -> ExitCode {
    eprintln!("error: {err}");
    ExitCode::from(1)
}

fn run_ledger_init(path: &std::path::Path) -> ExitCode {
    let ledger = match Ledger::init(path) {
        Ok(ledger) => ledger,
        Err(err) => return ledger_failure(&err),
    };
    match ledger.head() {
        Ok(head) => {
            println!("ledger created at {}", path.display());
            println!("head: seq {} entry_hash {}", head.seq, head.entry_hash);
            ExitCode::SUCCESS
        }
        Err(err) => ledger_failure(&err),
    }
}

fn run_ledger_append(
    path: &std::path::Path,
    case_id: CaseId,
    event: EventType,
    role: ActorRole,
    commitment: Hex32,
) -> ExitCode {
    match Ledger::open(path).append(case_id, event, role, commitment) {
        Ok(entry) => {
            println!(
                "appended seq {} ({}) to {}",
                entry.seq,
                entry.event_type,
                path.display()
            );
            println!("head: seq {} entry_hash {}", entry.seq, entry.entry_hash);
            ExitCode::SUCCESS
        }
        Err(err) => {
            if matches!(err, StoreError::Invalid(_)) {
                eprintln!("error: {err}");
                eprintln!(
                    "refusing to append to a ledger that does not verify; nothing was written"
                );
                return ExitCode::from(1);
            }
            ledger_failure(&err)
        }
    }
}

fn run_ledger_verify(path: &std::path::Path) -> ExitCode {
    let report = match Ledger::open(path).verify() {
        Ok(report) => report,
        Err(err) => return ledger_failure(&err),
    };
    if let Some(err) = &report.error {
        eprintln!("error: {err}");
        eprintln!(
            "ledger at {} does not verify ({} entries before the first problem)",
            path.display(),
            report.entries
        );
        return ExitCode::from(1);
    }
    println!(
        "ledger at {}: {} entries, no problems found",
        path.display(),
        report.entries
    );
    if let Some(head) = report.head {
        println!("head: seq {} entry_hash {}", head.seq, head.entry_hash);
    }
    println!(
        "note: this check cannot see entries removed from the end. Compare the head above with \
         one you published or anchored elsewhere."
    );
    ExitCode::SUCCESS
}

fn run_ledger_head(path: &std::path::Path) -> ExitCode {
    match Ledger::open(path).head() {
        Ok(head) => {
            println!("seq: {}", head.seq);
            println!("entry_hash: {}", head.entry_hash);
            ExitCode::SUCCESS
        }
        Err(err) => ledger_failure(&err),
    }
}

/// Print the problems of a case report to stderr, one per line, then a count.
fn print_case_problems(report: &case_validate::Report, path: &std::path::Path) {
    for issue in &report.issues {
        eprintln!("error: {issue}");
    }
    let count = report.issues.len();
    eprintln!(
        "{count} problem{} found in {}",
        if count == 1 { "" } else { "s" },
        path.display()
    );
}

fn run_cases_validate(path: &std::path::Path, taxonomy: &std::path::Path) -> ExitCode {
    let report = case_validate::validate_path(path, taxonomy);
    if !report.is_ok() {
        print_case_problems(&report, path);
        return ExitCode::from(1);
    }
    println!(
        "{} cases at {}: no problems found",
        report.cases.len(),
        path.display()
    );
    for note in &report.notes {
        println!("note: {note}");
    }
    ExitCode::SUCCESS
}

fn run_cases_summary(path: &std::path::Path, taxonomy: &std::path::Path) -> ExitCode {
    let report = case_validate::validate_path(path, taxonomy);
    if !report.is_ok() {
        print_case_problems(&report, path);
        eprintln!("not counting an invalid case set: fix the problems above first");
        return ExitCode::from(1);
    }
    let summary = case_summary::summarize(&report.cases, &report.taxonomy);
    println!(
        "{} cases ({} with limited public information), {} source entries",
        summary.cases, summary.limited_information, summary.sources
    );
    for axis in &summary.axes {
        let mut parts: Vec<String> = axis
            .values
            .iter()
            .map(|(value, count)| format!("{value} {count}"))
            .collect();
        if axis.not_stated > 0 {
            parts.push(format!("(record silent) {}", axis.not_stated));
        }
        if parts.is_empty() {
            parts.push("(nothing coded)".to_string());
        }
        println!("{}: {}", axis.axis, parts.join(", "));
    }
    println!(
        "A case counts once per value it codes, so an axis can total more than the number of \
         cases. These are counts of a hand-picked seed set, not of how common anything is."
    );
    ExitCode::SUCCESS
}

/// Build every output and list the files written. Problems go to stderr, one per line.
fn run_taxonomy_build(path: &std::path::Path, out: &std::path::Path) -> ExitCode {
    match build::build_all(path, out) {
        Ok(files) => {
            println!(
                "taxonomy at {}: wrote {} files to {}",
                path.display(),
                files.len(),
                out.display()
            );
            for file in &files {
                println!("  {file}");
            }
            println!(
                "The Uwazi CSVs and the GlobaLeaks questionnaire are experimental until they have \
                 been imported on a live instance (see docs/research/)."
            );
            ExitCode::SUCCESS
        }
        Err(err) => {
            for issue in err.issues() {
                eprintln!("error: {issue}");
            }
            eprintln!("error: {err}");
            ExitCode::from(1)
        }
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
    fn parses_taxonomy_build_with_default_paths() {
        let cli = Cli::try_parse_from(["nancy", "taxonomy", "build"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Taxonomy(TaxonomyArgs {
                command: TaxonomyCommand::Build {
                    path: PathBuf::from("taxonomy/v0"),
                    out: PathBuf::from("build"),
                }
            })
        );
    }

    #[test]
    fn parses_taxonomy_build_with_paths() {
        let cli = Cli::try_parse_from([
            "nancy", "taxonomy", "build", "--path", "/tmp/t", "--out", "/tmp/o",
        ])
        .unwrap();
        assert_eq!(
            cli.command,
            Command::Taxonomy(TaxonomyArgs {
                command: TaxonomyCommand::Build {
                    path: PathBuf::from("/tmp/t"),
                    out: PathBuf::from("/tmp/o"),
                }
            })
        );
    }

    #[test]
    fn parses_cases_validate_with_default_paths() {
        let cli = Cli::try_parse_from(["nancy", "cases", "validate"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Cases(CasesArgs {
                command: CasesCommand::Validate {
                    path: PathBuf::from("cases/public"),
                    taxonomy: PathBuf::from("taxonomy/v0"),
                }
            })
        );
    }

    #[test]
    fn parses_cases_summary_with_paths() {
        let cli = Cli::try_parse_from([
            "nancy",
            "cases",
            "summary",
            "--path",
            "/tmp/c",
            "--taxonomy",
            "/tmp/t",
        ])
        .unwrap();
        assert_eq!(
            cli.command,
            Command::Cases(CasesArgs {
                command: CasesCommand::Summary {
                    path: PathBuf::from("/tmp/c"),
                    taxonomy: PathBuf::from("/tmp/t"),
                }
            })
        );
    }

    #[test]
    fn cases_without_subcommand_is_an_error() {
        assert!(Cli::try_parse_from(["nancy", "cases"]).is_err());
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
