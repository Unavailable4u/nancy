// SPDX-License-Identifier: AGPL-3.0-or-later
//! Command line entry point. Each patch adds a sub-command group here.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand};

use crate::aggregate::commands as aggregate_commands;
use crate::cases::{self, summary as case_summary, validate as case_validate};
use crate::claims::commands as claims_commands;
use crate::export::{self, commands as export_commands};
use crate::ledger::{ActorRole, CaseId, EventType, Hex32, Ledger, StoreError};
use crate::lifecycle::{self, intake as lifecycle_intake};
use crate::promotion::{self, Gate, PromotionError};
use crate::receipt::external::TsaTrust;
use crate::receipt::{commands as receipt_commands, Method};
use crate::regime::{self, commands as regime_commands};
use crate::shred::{self, KeyStore, PayloadStore, RecordId, ShredError};
use crate::tagging::{self, commands as tagging_commands, proposal::Hosting, Language};
use crate::taxonomy::{self, build, crosswalk, validate};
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
    /// Work with crypto-shredding: per-record keys, encrypted payloads, shredding.
    Shred(ShredArgs),
    /// Work with the case lifecycle: record a step, show states, check drift from the intake tool.
    Lifecycle(LifecycleArgs),
    /// Work with the promotion gate: turn a confidential report into a de-identified record, after
    /// a risk checklist and a recorded decision.
    Promote(PromoteArgs),
    /// Work with evidence receipts: hash a file, get the hash time-stamped, check a receipt.
    Receipt(ReceiptArgs),
    /// Work with clause tagging: tag the passages of policy texts with a model's help and a
    /// person's review, and measure how well it works.
    Tagging(TaggingArgs),
    /// Work with the claims-diff feed: what changed in tagged clauses, confirmed by a person.
    Claims(ClaimsArgs),
    /// Work with the Chile regime map: which Chilean rules may cover which incidents, dated and
    /// sourced, published only after lawyers have reviewed each row.
    Regime(RegimeArgs),
    /// Work with aggregate counts: counts per taxonomy term with small cells hidden, a check
    /// between two releases, and the report for legislators and regulators.
    Aggregate(AggregateArgs),
    /// Export public case records to the OECD common AI incident reporting framework, one record
    /// at a time, each approved by a person. Nothing is sent anywhere.
    Export(ExportArgs),
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct ExportArgs {
    #[command(subcommand)]
    pub command: ExportCommand,
}

/// What every export command reads.
#[derive(Args, Debug, PartialEq, Eq)]
pub struct ExportInputs {
    /// `oecd`, or `iso-25870` (refused: the standard is not published).
    #[arg(long, default_value = "oecd")]
    pub format: export_commands::ExportFormat,
    /// Taxonomy directory, with the crosswalk and the field list.
    #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
    pub taxonomy: PathBuf,
    /// Public case records. Only these can be exported.
    #[arg(long, default_value = cases::DEFAULT_PATH)]
    pub cases: PathBuf,
    /// Folder with mapping.yaml, submitter.yaml and records/<case>.yaml.
    #[arg(long, default_value = export::DEFAULT_PATH)]
    pub export: PathBuf,
}

impl From<ExportInputs> for export_commands::Inputs {
    fn from(inputs: ExportInputs) -> Self {
        export_commands::Inputs {
            taxonomy: inputs.taxonomy,
            cases: inputs.cases,
            export: inputs.export,
            format: inputs.format,
        }
    }
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum ExportCommand {
    /// Say which cases are ready and what blocks the others. Exits with code 1 if any is blocked.
    Check {
        /// One case; all of them if left out.
        case: Option<String>,
        #[command(flatten)]
        inputs: ExportInputs,
    },
    /// Print the draft record of one case and the digest needed to approve it.
    Preview {
        case: String,
        #[command(flatten)]
        inputs: ExportInputs,
    },
    /// Record in a ledger that a person approves the record with this digest.
    Approve {
        case: String,
        /// The ledger the approval is appended to (see `nancy ledger init`).
        #[arg(long)]
        ledger: PathBuf,
        /// Who approves, as a role and never a name. `system` is refused.
        #[arg(long = "role", value_parser = parse_role)]
        role: ActorRole,
        /// The digest printed by `preview` for the record you read.
        #[arg(long)]
        digest: String,
        /// Where to write the approval file. Must not exist.
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        inputs: ExportInputs,
    },
    /// Write the final record, only if the ledger backs an approval of exactly this record.
    Write {
        case: String,
        #[arg(long)]
        ledger: PathBuf,
        /// The approval file written by `approve`.
        #[arg(long)]
        approval: PathBuf,
        /// Where to write the record. Must not exist.
        #[arg(long)]
        out: PathBuf,
        #[command(flatten)]
        inputs: ExportInputs,
    },
    /// Check an exported file against the field list.
    Validate {
        file: PathBuf,
        #[command(flatten)]
        inputs: ExportInputs,
    },
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct PromoteArgs {
    #[command(subcommand)]
    pub command: PromoteCommand,
}

/// What `promote check` and `promote add` share: the ledger, the stores, the case, who is acting,
/// and the form. The form is read from a file or from standard input, never from an argument:
/// an argument ends up in the shell history, and the form is the record before it is encrypted.
#[derive(Args, Debug, PartialEq, Eq)]
pub struct PromoteInput {
    /// The ledger file.
    pub ledger: PathBuf,
    #[command(flatten)]
    pub stores: StoreArgs,
    /// The case, as an opaque random UUID version 4. It must be `triaged`.
    #[arg(long, value_parser = parse_case_id)]
    pub case_id: CaseId,
    /// Who is promoting, as a role and never a name. `system` is refused: a person decides.
    #[arg(long = "role", value_parser = parse_role, default_value = "recipient")]
    pub role: ActorRole,
    /// The filled-in form as JSON (see `nancy promote template`), or `-` for standard input.
    /// Prefer `-`: a form saved as a file is a plaintext copy of the record on disk, which the
    /// data-protection design says must not exist.
    #[arg(long)]
    pub form: PathBuf,
    /// Taxonomy directory the form is read against.
    #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
    pub taxonomy: PathBuf,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum PromoteCommand {
    /// Print an empty form as JSON on standard output, and the allowed values of every field on
    /// standard error. Every question is `null`, so a form left unfilled is refused.
    Template {
        /// Taxonomy directory the form is built from.
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
    /// A dry run of `add`: validate the form, run the risk checklist and say what the decision
    /// still lacks. Writes nothing. Exits with code 1 if `add` would refuse.
    Check {
        #[command(flatten)]
        input: PromoteInput,
    },
    /// Promote: check the form, the risks and the decision, then seal the de-identified record as
    /// the payload of a `promoted` ledger entry. The check and the append are one atomic action.
    /// A refusal writes nothing.
    Add {
        #[command(flatten)]
        input: PromoteInput,
    },
    /// Check every `promoted` entry in the ledger is backed by a valid record of the gate, and list
    /// the overrides to read at each release. Needs the KEK. Exits with code 1 if an entry is not
    /// backed, which is how a promotion written around the gate shows up.
    Audit {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// Taxonomy directory the records are checked against (the version they were made with).
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct LifecycleArgs {
    #[command(subcommand)]
    pub command: LifecycleCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum LifecycleCommand {
    /// Record one step of a case. The state machine checks it first, under the ledger's lock; an
    /// illegal step writes nothing. The step's transition record is sealed as the entry's payload.
    Transition {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// The case, as an opaque random UUID version 4 (see `nancy ledger new-case-id`).
        #[arg(long, value_parser = parse_case_id)]
        case_id: CaseId,
        /// The step: the lifecycle event the case moves into.
        #[arg(long = "event", value_parser = parse_event)]
        event: EventType,
        /// Who acted, as a role and never a name.
        #[arg(long = "role", value_parser = parse_role)]
        role: ActorRole,
    },
    /// Print every case's state, and how many cases are in each state. Verifies the ledger first.
    /// Exits with code 1 if an entry breaks the lifecycle rules.
    Status {
        /// The ledger file.
        ledger: PathBuf,
    },
    /// Check a status configuration file (`deploy/globaleaks/`). Offline.
    CheckConfig {
        /// The configuration file.
        path: PathBuf,
    },
    /// Compare the ledger with a status export from the intake tool, by counts. Exits with code 1
    /// if anything has drifted. See docs/decisions/ADR-0008-case-lifecycle.md.
    Drift {
        /// The ledger file.
        ledger: PathBuf,
        /// The status export (`nancy-globaleaks-status-export`): counts per status, no report data.
        #[arg(long)]
        export: PathBuf,
    },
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
    /// Check every rule of the format, and every anchor stored next to the ledger. Exits with
    /// code 1 and names the first bad entry, or the failing anchor, if any rule fails. Without
    /// anchors it cannot see entries cut off the end; with them it sees any cut behind the
    /// latest anchor. With --anchors or --ca-file, finding nothing to check is also a failure;
    /// --ca-file needs at least one time-stamp token.
    Verify {
        /// The ledger file.
        path: PathBuf,
        /// The folder holding the anchors. Default: `<ledger>.anchors`. Point this at a copy
        /// kept somewhere the ledger's host cannot reach to defeat a rewrite of both.
        #[arg(long)]
        anchors: Option<PathBuf>,
        /// The time-stamp authority's certificate authority file. Also checks the signature of
        /// every time-stamp token among the anchors, with `openssl`.
        #[arg(long = "ca-file")]
        ca_file: Option<PathBuf>,
        /// Certificates the tokens do not carry (needs --ca-file).
        #[arg(long, requires = "ca_file")]
        untrusted: Option<PathBuf>,
    },
    /// Anchor the head: have an outside party time-stamp it, so entries cut off the end later
    /// can be seen. Two steps, and Nancy sends nothing. Without --proof it writes the statement
    /// to be stamped and says how; with --proof it checks the answer and stores it.
    Anchor {
        /// The ledger file.
        path: PathBuf,
        /// How the statement is stamped: `tsa` (an RFC 3161 time-stamp authority) or `ots`
        /// (OpenTimestamps).
        #[arg(long, value_parser = parse_method)]
        method: Method,
        /// The folder to keep anchors in. Default: `<ledger>.anchors`.
        #[arg(long)]
        anchors: Option<PathBuf>,
        /// The answer to store: the `.tsr` the authority returned, or the `.ots` proof.
        #[arg(long)]
        proof: Option<PathBuf>,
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

#[derive(Args, Debug, PartialEq, Eq)]
pub struct ShredArgs {
    #[command(subcommand)]
    pub command: ShredCommand,
}

/// Where a shredding setup keeps its three secrets-bearing pieces. All are kept out of git
/// (red line 16); the KEK is kept apart from every backup of the other two (red line 15).
#[derive(Args, Debug, PartialEq, Eq)]
pub struct StoreArgs {
    /// The key store directory: each record's key and salt, wrapped by the KEK.
    #[arg(long)]
    pub keystore: PathBuf,
    /// The payload store directory: ciphertext only.
    #[arg(long)]
    pub payloads: PathBuf,
    /// The KEK file (32 bytes, mode 0600), kept apart from every backup of the key store.
    #[arg(long)]
    pub kek: PathBuf,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum ShredCommand {
    /// Create a KEK file, a key store and a payload store. Refuses to overwrite any of them.
    Init {
        #[command(flatten)]
        stores: StoreArgs,
    },
    /// Encrypt a JSON payload, store it, commit to it and append the ledger entry, in one step.
    /// The payload is read from a file, or from standard input with `-`, never from an argument.
    Add {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// The case, as an opaque random UUID version 4 (see `nancy ledger new-case-id`).
        #[arg(long, value_parser = parse_case_id)]
        case_id: CaseId,
        /// What happened.
        #[arg(long = "event", value_parser = parse_event)]
        event: EventType,
        /// Who acted, as a role and never a name.
        #[arg(long = "role", value_parser = parse_role)]
        role: ActorRole,
        /// A file holding the payload as JSON (integers only, no floats), or `-` for standard input.
        #[arg(long)]
        payload_file: PathBuf,
    },
    /// Decrypt a record and check its commitment against the ledger. Prints the result, never
    /// the content. Exits with code 1 if the record is shredded or does not check out.
    Check {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// The record, as `<case-id>:<seq>` (printed by `nancy shred add`).
        #[arg(long, value_parser = parse_record_id)]
        record_id: RecordId,
    },
    /// Shred a record: destroy its key, salt and ciphertext, then append `record_shredded`.
    /// Safe to repeat. This is not legal deletion; see docs/security/shredding-limits.md.
    Record {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// The record, as `<case-id>:<seq>`.
        #[arg(long, value_parser = parse_record_id)]
        record_id: RecordId,
        /// Who acts, as a role and never a name.
        #[arg(long = "role", value_parser = parse_role, default_value = "custodian")]
        role: ActorRole,
    },
    /// After restoring a key store or payload store from a backup, destroy again everything the
    /// ledger says was shredded. Run it on every restore, before anything reads the stores.
    Replay {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
    },
    /// Make a new KEK and a new key store holding the same records' keys wrapped under it, and
    /// retire the old key store. Payloads and ledger do not change. Nothing old is destroyed:
    /// do that by hand once the new one is checked. See docs/operations/key-management.md.
    RotateKek {
        /// The ledger file. Its shredded records are not carried over.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// Where to create the new key store. Must not exist.
        #[arg(long)]
        new_keystore: PathBuf,
        /// Where to create the new KEK file. Must not exist; keep it apart from the key store.
        #[arg(long)]
        new_kek: PathBuf,
    },
    /// Run a synthetic end-to-end demonstration in a temporary directory: five records, one
    /// shredded, everything checked. Exits with code 1 if shredding stops working.
    Demo,
}

fn parse_record_id(text: &str) -> Result<RecordId, String> {
    text.parse()
        .map_err(|err: shred::BadRecordId| err.to_string())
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

fn parse_method(text: &str) -> Result<Method, String> {
    text.parse()
        .map_err(|()| "a method is `tsa` (a time-stamp authority) or `ots` (OpenTimestamps)".into())
}

fn parse_hash(text: &str) -> Result<Hex32, String> {
    text.parse()
        .map_err(|_| "a hash is 64 lowercase hex characters (a SHA-256 value)".to_string())
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct ReceiptArgs {
    #[command(subcommand)]
    pub command: ReceiptCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum ReceiptCommand {
    /// Print the SHA-256 of a file, reading it in pieces. The file is not copied or stored and
    /// its name is not recorded. Use `-` for standard input.
    Hash {
        /// The file to hash.
        file: PathBuf,
    },
    /// Get a hash time-stamped by an outside party. Two steps, and Nancy sends nothing. Without
    /// --response it writes the request for a time-stamp authority (or says how to use `ots`);
    /// with --response it checks the answer covers the hash and keeps it as the receipt.
    Stamp {
        /// The SHA-256 to stamp (from `nancy receipt hash`).
        #[arg(value_parser = parse_hash)]
        hash: Hex32,
        /// `tsa` (an RFC 3161 time-stamp authority) or `ots` (OpenTimestamps).
        #[arg(long, value_parser = parse_method)]
        method: Method,
        /// Where to write the request (`tsa`). Default: the first 16 characters of the hash plus
        /// `.tsq`, in this folder. Never overwrites.
        #[arg(long = "request-out", conflicts_with = "response")]
        request_out: Option<PathBuf>,
        /// The authority's answer (`.tsr`), or the OpenTimestamps proof (`.ots`).
        #[arg(long, requires = "out")]
        response: Option<PathBuf>,
        /// Where to keep the receipt. Never overwrites.
        #[arg(long, requires = "response")]
        out: Option<PathBuf>,
    },
    /// Check that a receipt was issued for exactly this file. Exits with code 1 if it was not.
    /// Nancy checks the match; with --ca-file it also has `openssl` check the authority's
    /// signature. It does not check OpenTimestamps proofs against Bitcoin (use `ots verify`).
    Verify {
        /// The receipt: a `.tsr` or `.ots` file.
        receipt: PathBuf,
        /// The file the receipt is for. Use `-` for standard input.
        file: PathBuf,
        /// The time-stamp authority's certificate authority file (a `.tsr` receipt only).
        #[arg(long = "ca-file")]
        ca_file: Option<PathBuf>,
        /// Certificates the token does not carry (needs --ca-file).
        #[arg(long, requires = "ca_file")]
        untrusted: Option<PathBuf>,
    },
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct TaggingArgs {
    #[command(subcommand)]
    pub command: TaggingCommand,
}

fn parse_language(text: &str) -> Result<Language, String> {
    text.parse()
}

fn parse_hosting(text: &str) -> Result<Hosting, String> {
    text.parse()
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum TaggingCommand {
    /// Check that every clause tag has a full definition in English and Spanish, with examples,
    /// and say how many Spanish definitions still wait for a native reviewer.
    CheckDefinitions {
        /// Taxonomy directory (contains clause_tags.yaml).
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
    /// Print the prompt to give a model for one policy text. Nancy runs no model and sends
    /// nothing: you give this text to the model you chose (a local open-weight one by preference).
    Prompt {
        /// The document, as a path under the versions folder without `.md`.
        #[arg(long)]
        doc: String,
        /// The language of the policy text: `en` or `es`.
        #[arg(long, value_parser = parse_language)]
        language: Language,
        /// Folder of version texts (an Open Terms Archive versions repository).
        #[arg(long)]
        versions: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// The prompt template.
        #[arg(long, default_value = tagging::DEFAULT_PROMPT_TEMPLATE)]
        template: PathBuf,
    },
    /// Read a model's answer, check each proposed tag against the text, and keep the run: model,
    /// version, prompt and definitions are recorded. Entries whose quote is not in the text, or
    /// not unique, or whose tag is unknown, are thrown away and counted.
    Import {
        #[arg(long)]
        doc: String,
        #[arg(long, value_parser = parse_language)]
        language: Language,
        #[arg(long)]
        versions: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// The prompt template the model was given (its hash is recorded).
        #[arg(long, default_value = tagging::DEFAULT_PROMPT_TEMPLATE)]
        template: PathBuf,
        /// The model's answer, as a file.
        #[arg(long)]
        output: PathBuf,
        /// The model's name, as you call it.
        #[arg(long)]
        model: String,
        /// Its version, build or quantisation.
        #[arg(long = "model-version")]
        model_version: String,
        /// `local` (an open-weight model on your own machine) or `hosted`.
        #[arg(long, value_parser = parse_hosting)]
        hosting: Hosting,
        /// Day of the run, YYYY-MM-DD. Default: today (UTC).
        #[arg(long = "run-date")]
        run_date: Option<String>,
        /// Folder the run is kept in, one file per run. Never overwrites.
        #[arg(long)]
        proposals: PathBuf,
    },
    /// Write the review CSV for every run in the proposals folder: one row per proposed tag, to be
    /// opened in a spreadsheet and decided by a person. Never overwrites.
    ReviewExport {
        #[arg(long)]
        proposals: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Check a reviewed CSV: what would be published, what awaits a decision, which documents
    /// changed since they were reviewed. Exits 1 on any problem; with --strict also when anything
    /// is undecided or stale.
    Status {
        #[arg(long)]
        review: PathBuf,
        #[arg(long)]
        proposals: PathBuf,
        #[arg(long)]
        versions: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        #[arg(long)]
        strict: bool,
    },
    /// Write the published tags: only those a person accepted or corrected, on a text that has not
    /// changed since. Never overwrites.
    Publish {
        #[arg(long)]
        review: PathBuf,
        #[arg(long)]
        proposals: PathBuf,
        #[arg(long)]
        versions: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Compare the model's proposals with a hand-labelled gold set: precision and recall per tag,
    /// per run setting and per language, failures included.
    Evaluate {
        #[arg(long)]
        gold: PathBuf,
        #[arg(long)]
        proposals: PathBuf,
        #[arg(long)]
        versions: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// Write the report as Markdown here (never overwrites) instead of printing it.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Measure agreement between two gold files: the same labeller twice, or two labellers.
    Agreement {
        first: PathBuf,
        second: PathBuf,
        #[arg(long)]
        versions: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
}

fn run_tagging(command: TaggingCommand) -> ExitCode {
    match command {
        TaggingCommand::CheckDefinitions { taxonomy } => {
            tagging_commands::check_definitions(&taxonomy)
        }
        TaggingCommand::Prompt {
            doc,
            language,
            versions,
            taxonomy,
            template,
        } => tagging_commands::prompt(&doc, language, &versions, &taxonomy, &template),
        TaggingCommand::Import {
            doc,
            language,
            versions,
            taxonomy,
            template,
            output,
            model,
            model_version,
            hosting,
            run_date,
            proposals,
        } => tagging_commands::import(&tagging_commands::ImportArgs {
            doc: &doc,
            language,
            versions: &versions,
            taxonomy: &taxonomy,
            template: &template,
            output: &output,
            model: &model,
            model_version: &model_version,
            hosting,
            run_date: run_date.as_deref(),
            proposals: &proposals,
        }),
        TaggingCommand::ReviewExport {
            proposals,
            taxonomy,
            out,
        } => tagging_commands::review_export(&proposals, &taxonomy, &out),
        TaggingCommand::Status {
            review,
            proposals,
            versions,
            taxonomy,
            strict,
        } => tagging_commands::status(&review, &proposals, &versions, &taxonomy, strict),
        TaggingCommand::Publish {
            review,
            proposals,
            versions,
            taxonomy,
            out,
        } => tagging_commands::publish(&review, &proposals, &versions, &taxonomy, &out),
        TaggingCommand::Evaluate {
            gold,
            proposals,
            versions,
            taxonomy,
            out,
        } => tagging_commands::evaluate(&gold, &proposals, &versions, &taxonomy, out.as_deref()),
        TaggingCommand::Agreement {
            first,
            second,
            versions,
            taxonomy,
        } => tagging_commands::agreement(&first, &second, &versions, &taxonomy),
    }
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct RegimeArgs {
    #[command(subcommand)]
    pub command: RegimeCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum RegimeCommand {
    /// Check the regime files: ids against the taxonomy, sources, dates, review records and wording.
    /// Exit code 1 and a list of problems on failure.
    Validate {
        /// Folder with instruments.yaml, timeline.yaml and coverage.yaml.
        #[arg(long, default_value = regime::DEFAULT_PATH)]
        path: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
    },
    /// Write the machine-readable file and the English and Spanish pages. Only rows a lawyer has
    /// reviewed are included. Writes nothing if the files do not validate.
    Build {
        #[arg(long, default_value = regime::DEFAULT_PATH)]
        path: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        #[arg(long, default_value = "build/regime")]
        out: PathBuf,
        /// Make a DRAFT with every row, reviewed or not, under other file names and with a banner.
        /// A draft is not for publication.
        #[arg(long)]
        include_unreviewed: bool,
    },
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct AggregateArgs {
    #[command(subcommand)]
    pub command: AggregateCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum AggregateCommand {
    /// Count the promoted records per taxonomy term and write a release: counts with every cell
    /// below k hidden, and more cells hidden so none can be found by subtraction. Never writes
    /// a percentage. The release is a DRAFT until Kamanau sets k.
    Build {
        /// The ledger file.
        ledger: PathBuf,
        #[command(flatten)]
        stores: StoreArgs,
        /// The threshold. The default is a conservative placeholder; this can raise it, not lower it.
        #[arg(long)]
        k: Option<u64>,
        /// An earlier release to compare with (repeat for several). Refuses to write if the new
        /// release would reveal what an earlier one hides. Give every release already published.
        #[arg(long)]
        previous: Vec<PathBuf>,
        /// Taxonomy directory.
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// Where to write the release.
        #[arg(long, default_value = "build/aggregate/release.json")]
        out: PathBuf,
    },
    /// The differencing check: compare two releases and refuse the pair if publishing both would
    /// show how few records changed or reveal a hidden cell. Exit code 1 on a problem.
    Check {
        /// The earlier release.
        previous: PathBuf,
        /// The later release.
        next: PathBuf,
    },
    /// Write the report in English and Spanish from a release, with the reviewed regime gaps and
    /// the public cases. A DRAFT while k is a placeholder.
    Report {
        /// The release file.
        release: PathBuf,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// The regime map folder.
        #[arg(long, default_value = regime::DEFAULT_PATH)]
        regime: PathBuf,
        /// The public cases folder.
        #[arg(long, default_value = "cases/public")]
        cases: PathBuf,
        /// Where to write the report files.
        #[arg(long, default_value = "build/aggregate")]
        out: PathBuf,
    },
}

#[derive(Args, Debug, PartialEq, Eq)]
pub struct ClaimsArgs {
    #[command(subcommand)]
    pub command: ClaimsCommand,
}

#[derive(Subcommand, Debug, PartialEq, Eq)]
pub enum ClaimsCommand {
    /// List the recorded versions of a document: date, commit and text hash, newest first.
    History {
        /// A local clone of the versions repository. Nancy fetches nothing.
        #[arg(long = "versions-repo")]
        versions_repo: PathBuf,
        /// The document, as a path in the repository without `.md`.
        #[arg(long)]
        doc: String,
    },
    /// Find the tagged passages that were added, removed or changed between two versions.
    Draft {
        #[arg(long = "versions-repo")]
        versions_repo: PathBuf,
        #[arg(long)]
        doc: String,
        /// The earlier version (a commit). Default: the one recorded before --to.
        #[arg(long)]
        from: Option<String>,
        /// The later version (a commit).
        #[arg(long, default_value = "HEAD")]
        to: String,
        /// A tags file from `nancy tagging publish`. Repeat it: one for each version.
        #[arg(long)]
        tags: Vec<PathBuf>,
        /// You read this version and it has no tagged clause: `before` or `after`.
        #[arg(long = "no-tags", value_parser = ["before", "after"])]
        no_tags: Vec<String>,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// Folder the draft is kept in. Never overwrites.
        #[arg(long)]
        drafts: PathBuf,
    },
    /// Write the review CSV for every draft: one row per change, for a person to decide.
    ReviewExport {
        #[arg(long)]
        drafts: PathBuf,
        #[arg(long)]
        out: PathBuf,
    },
    /// Turn the rows a person marked `publish` into entries, after checking them against the
    /// versions repository. All rows must be sound or nothing is written.
    Approve {
        #[arg(long)]
        review: PathBuf,
        #[arg(long)]
        drafts: PathBuf,
        #[arg(long = "versions-repo")]
        versions_repo: PathBuf,
        /// The https address of the public versions repository, for links to exact versions.
        #[arg(long = "versions-url")]
        versions_url: String,
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        taxonomy: PathBuf,
        /// The public cases a change may link to.
        #[arg(long, default_value = cases::DEFAULT_PATH)]
        cases: PathBuf,
        /// Folder of published entries. Keep it in version control.
        #[arg(long)]
        entries: PathBuf,
        /// Day of publication, YYYY-MM-DD. Default: today (UTC).
        #[arg(long)]
        date: Option<String>,
    },
    /// Correct or retract an entry in public. The entry itself is not edited.
    Correct {
        #[arg(long)]
        entries: PathBuf,
        #[arg(long)]
        id: String,
        /// Withdraw the entry.
        #[arg(long)]
        retract: bool,
        /// What was wrong, in English.
        #[arg(long = "note-en")]
        note_en: String,
        /// What was wrong, in Spanish.
        #[arg(long = "note-es")]
        note_es: String,
        #[arg(long = "summary-en")]
        summary_en: Option<String>,
        #[arg(long = "summary-es")]
        summary_es: Option<String>,
        #[arg(long)]
        class: Option<String>,
        /// recipient, custodian, lawyer or maintainer.
        #[arg(long)]
        role: String,
        #[arg(long)]
        date: Option<String>,
    },
    /// Write the static site and Atom feeds, English and Spanish, from the entries.
    Build {
        #[arg(long)]
        entries: PathBuf,
        #[arg(long)]
        out: PathBuf,
        /// The https address the site will be served from.
        #[arg(long = "site-url")]
        site_url: String,
        /// Where errors are reported: an https or mailto address.
        #[arg(long)]
        contact: String,
    },
}

fn run_claims(command: ClaimsCommand) -> ExitCode {
    match command {
        ClaimsCommand::History { versions_repo, doc } => {
            claims_commands::history(&versions_repo, &doc)
        }
        ClaimsCommand::Draft {
            versions_repo,
            doc,
            from,
            to,
            tags,
            no_tags,
            taxonomy,
            drafts,
        } => claims_commands::draft(&claims_commands::DraftArgs {
            versions_repo: &versions_repo,
            doc: &doc,
            from: from.as_deref(),
            to: &to,
            tags: &tags,
            no_tags: &no_tags,
            taxonomy: &taxonomy,
            drafts: &drafts,
        }),
        ClaimsCommand::ReviewExport { drafts, out } => {
            claims_commands::review_export(&drafts, &out)
        }
        ClaimsCommand::Approve {
            review,
            drafts,
            versions_repo,
            versions_url,
            taxonomy,
            cases,
            entries,
            date,
        } => claims_commands::approve(&claims_commands::ApproveArgs {
            review: &review,
            drafts: &drafts,
            versions_repo: &versions_repo,
            versions_url: &versions_url,
            taxonomy: &taxonomy,
            cases: &cases,
            entries: &entries,
            date: date.as_deref(),
        }),
        ClaimsCommand::Correct {
            entries,
            id,
            retract,
            note_en,
            note_es,
            summary_en,
            summary_es,
            class,
            role,
            date,
        } => claims_commands::correct(&claims_commands::CorrectArgs {
            entries: &entries,
            id: &id,
            retract,
            note_en: &note_en,
            note_es: &note_es,
            summary_en: summary_en.as_deref(),
            summary_es: summary_es.as_deref(),
            class: class.as_deref(),
            role: &role,
            date: date.as_deref(),
        }),
        ClaimsCommand::Build {
            entries,
            out,
            site_url,
            contact,
        } => claims_commands::build(&entries, &out, &site_url, &contact),
    }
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
    /// Check the mappings in crosswalk/ against the taxonomy and the local copies of the target
    /// lists. Offline. Exits with code 1 and lists every problem if any rule fails.
    CrosswalkCheck {
        /// Taxonomy directory (contains axes/, crosswalk/, VERSION and CHANGELOG.md).
        #[arg(long, default_value = taxonomy::DEFAULT_PATH)]
        path: PathBuf,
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
            TaxonomyCommand::CrosswalkCheck { path } => run_crosswalk_check(&path),
        },
        Command::Cases(args) => match args.command {
            CasesCommand::Validate { path, taxonomy } => run_cases_validate(&path, &taxonomy),
            CasesCommand::Summary { path, taxonomy } => run_cases_summary(&path, &taxonomy),
        },
        Command::Ledger(args) => run_ledger(args.command),
        Command::Shred(args) => run_shred(args.command),
        Command::Lifecycle(args) => run_lifecycle(args.command),
        Command::Promote(args) => run_promote(args.command),
        Command::Receipt(args) => run_receipt(args.command),
        Command::Tagging(args) => run_tagging(args.command),
        Command::Claims(args) => run_claims(args.command),
        Command::Aggregate(args) => run_aggregate(args.command),
        Command::Export(args) => run_export(args.command),
        Command::Regime(args) => match args.command {
            RegimeCommand::Validate { path, taxonomy } => {
                regime_commands::validate(&path, &taxonomy)
            }
            RegimeCommand::Build {
                path,
                taxonomy,
                out,
                include_unreviewed,
            } => regime_commands::build(&path, &taxonomy, &out, include_unreviewed),
        },
    }
}

fn run_export(command: ExportCommand) -> ExitCode {
    match command {
        ExportCommand::Check { case, inputs } => {
            export_commands::check(&inputs.into(), case.as_deref())
        }
        ExportCommand::Preview { case, inputs } => export_commands::preview(&inputs.into(), &case),
        ExportCommand::Approve {
            case,
            ledger,
            role,
            digest,
            out,
            inputs,
        } => export_commands::approve(&inputs.into(), &case, &ledger, role, &digest, &out),
        ExportCommand::Write {
            case,
            ledger,
            approval,
            out,
            inputs,
        } => export_commands::write(&inputs.into(), &case, &ledger, &approval, &out),
        ExportCommand::Validate { file, inputs } => {
            export_commands::validate(&inputs.into(), &file)
        }
    }
}

fn run_aggregate(command: AggregateCommand) -> ExitCode {
    match command {
        AggregateCommand::Build {
            ledger,
            stores,
            k,
            previous,
            taxonomy: taxonomy_path,
            out,
        } => {
            let taxonomy = match compile_taxonomy(&taxonomy_path) {
                Ok(taxonomy) => taxonomy,
                Err(code) => return code,
            };
            let (keys, payloads) = match open_stores(&stores) {
                Ok(opened) => opened,
                Err(err) => return shred_failure(&err),
            };
            aggregate_commands::build(&ledger, &keys, &payloads, &taxonomy, k, &previous, &out)
        }
        AggregateCommand::Check { previous, next } => aggregate_commands::check(&previous, &next),
        AggregateCommand::Report {
            release,
            taxonomy: taxonomy_path,
            regime: regime_dir,
            cases,
            out,
        } => {
            let taxonomy = match compile_taxonomy(&taxonomy_path) {
                Ok(taxonomy) => taxonomy,
                Err(code) => return code,
            };
            aggregate_commands::report(
                &release,
                &taxonomy,
                &regime_dir,
                &taxonomy_path,
                &cases,
                &out,
            )
        }
    }
}

fn run_receipt(command: ReceiptCommand) -> ExitCode {
    match command {
        ReceiptCommand::Hash { file } => receipt_commands::receipt_hash(&file),
        ReceiptCommand::Stamp {
            hash,
            method,
            request_out,
            response,
            out,
        } => receipt_commands::receipt_stamp(
            &hash,
            method,
            request_out.as_deref(),
            response.as_deref(),
            out.as_deref(),
        ),
        ReceiptCommand::Verify {
            receipt,
            file,
            ca_file,
            untrusted,
        } => receipt_commands::receipt_verify(
            &receipt,
            &file,
            ca_file.as_deref(),
            untrusted.as_deref(),
        ),
    }
}

fn run_lifecycle(command: LifecycleCommand) -> ExitCode {
    match command {
        LifecycleCommand::Transition {
            ledger,
            stores,
            case_id,
            event,
            role,
        } => run_lifecycle_transition(&ledger, &stores, case_id, event, role),
        LifecycleCommand::Status { ledger } => run_lifecycle_status(&ledger),
        LifecycleCommand::CheckConfig { path } => run_lifecycle_check_config(&path),
        LifecycleCommand::Drift { ledger, export } => run_lifecycle_drift(&ledger, &export),
    }
}

fn run_lifecycle_transition(
    ledger_path: &std::path::Path,
    stores: &StoreArgs,
    case_id: CaseId,
    event: EventType,
    role: ActorRole,
) -> ExitCode {
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    let ledger = Ledger::open(ledger_path);
    match lifecycle::record_transition(&ledger, &keys, &payloads, case_id, event, role) {
        Ok(done) => {
            let entry = &done.appended.entry;
            match done.from {
                Some(from) => println!("case {case_id}: {from} -> {}", done.to),
                None => println!("case {case_id}: begun, now {}", done.to),
            }
            println!(
                "appended seq {} ({}) to {}",
                entry.seq,
                entry.event_type,
                ledger_path.display()
            );
            println!("record id: {}", done.appended.record);
            println!("head: seq {} entry_hash {}", entry.seq, entry.entry_hash);
            ExitCode::SUCCESS
        }
        Err(err @ lifecycle::LifecycleError::Refused(_))
        | Err(err @ lifecycle::LifecycleError::PromotionNeedsGate) => {
            eprintln!("error: refused: {err}");
            eprintln!("nothing was stored or appended");
            ExitCode::from(1)
        }
        Err(err) => shred_failure(&err),
    }
}

fn run_lifecycle_status(ledger_path: &std::path::Path) -> ExitCode {
    // `entries` verifies the whole ledger and refuses one that does not verify.
    let entries = match Ledger::open(ledger_path).entries() {
        Ok(entries) => entries,
        Err(err) => return ledger_failure(&err),
    };
    let replayed = lifecycle::replay(&entries);
    println!("{:<38} {:<22} steps", "case", "state");
    for case in &replayed.cases {
        println!(
            "{:<38} {:<22} {}",
            case.case_id.to_string(),
            case.state.name(),
            case.steps
        );
    }
    println!();
    for (state, count) in replayed.counts() {
        println!("{:<22} {count}", state.name());
    }
    if replayed.violations.is_empty() {
        return ExitCode::SUCCESS;
    }
    eprintln!();
    for violation in &replayed.violations {
        eprintln!("error: seq {}: {}", violation.seq, violation.error);
    }
    eprintln!(
        "{} ledger entries break the lifecycle rules and were not applied. They were written with \
         `nancy ledger append`, which does not check them; use `nancy lifecycle transition`.",
        replayed.violations.len()
    );
    ExitCode::from(1)
}

/// The largest form `promote` will read. A form is a few hundred bytes; anything near this size
/// is not one.
const MAX_FORM_LEN: u64 = 64 * 1024;

fn run_promote(command: PromoteCommand) -> ExitCode {
    match command {
        PromoteCommand::Template { taxonomy } => run_promote_template(&taxonomy),
        PromoteCommand::Check { input } => run_promote_gate(&input, false),
        PromoteCommand::Add { input } => run_promote_gate(&input, true),
        PromoteCommand::Audit {
            ledger,
            stores,
            taxonomy,
        } => run_promote_audit(&ledger, &stores, &taxonomy),
    }
}

fn compile_taxonomy(path: &std::path::Path) -> Result<build::CompiledTaxonomy, ExitCode> {
    build::compile(path).map_err(|err| {
        for issue in err.issues() {
            eprintln!("error: {issue}");
        }
        eprintln!("error: {err}");
        ExitCode::from(1)
    })
}

fn run_promote_template(taxonomy_path: &std::path::Path) -> ExitCode {
    let taxonomy = match compile_taxonomy(taxonomy_path) {
        Ok(taxonomy) => taxonomy,
        Err(code) => return code,
    };
    println!("{:#}", promotion::template(&taxonomy));
    eprintln!("Allowed values (taxonomy {}):", taxonomy.version);
    eprintln!("  occurred_period: a year (2026) or a year and month (2026-03), never a day");
    for (axis, terms) in promotion::allowed_values(&taxonomy) {
        eprintln!("  {axis}: {}", terms.join(", "));
    }
    eprintln!(
        "  checklist.*: \"yes\" or \"no\", every question answered ({})",
        promotion::CHECKLIST_FIELDS.join(", ")
    );
    let flags: Vec<&str> = promotion::Flag::ALL
        .iter()
        .map(|flag| flag.code())
        .collect();
    eprintln!(
        "  decision.acknowledged / decision.overrides: flag codes ({})",
        flags.join(", ")
    );
    eprintln!(
        "  decision.second_approval: {{\"role\": \"<role>\"}} or {{\"exception\": \"{}\"}}",
        promotion::NO_SECOND_PERSON
    );
    eprintln!(
        "There is no field for text. Fill the form in and pipe it to `nancy promote check ... \
         --form -`; do not save a filled-in form to disk."
    );
    ExitCode::SUCCESS
}

/// Read the form from a file or standard input, refusing anything larger than a form can be.
fn read_form_input(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let limit = MAX_FORM_LEN + 1;
    let mut raw = Vec::new();
    let read = if path == std::path::Path::new("-") {
        std::io::stdin().lock().take(limit).read_to_end(&mut raw)
    } else {
        std::fs::File::open(path).and_then(|file| file.take(limit).read_to_end(&mut raw))
    };
    read.map_err(|err| format!("cannot read the form: {err}"))?;
    if raw.len() as u64 >= limit {
        return Err(format!(
            "the form is larger than {MAX_FORM_LEN} bytes; it holds taxonomy values and nothing else"
        ));
    }
    Ok(raw)
}

fn print_assessment(assessment: &promotion::Assessment) {
    println!(
        "risk checklist (k = {}, a placeholder until Patch 18 sets it with Kamanau):",
        assessment.k
    );
    if assessment.flags.is_empty() {
        println!("  no flag raised");
    }
    for flag in &assessment.flags {
        println!(
            "  {:<8} {:<17} ({}) {}",
            flag.severity().to_string().to_uppercase(),
            flag.code(),
            flag.rule(),
            flag.describe()
        );
    }
    println!(
        "  {} earlier promoted record(s) compared; with this one, {} share its combination of \
         period, affected group, context and harm type",
        assessment.compared, assessment.group_size
    );
    if assessment.unreadable > 0 {
        println!(
            "  {} earlier promoted entries could not be read or failed the audit checks and were \
             not compared; that can only add flags. Run `nancy promote audit`.",
            assessment.unreadable
        );
    }
    println!(
        "note: while few records exist every record is rare, so nothing is publishable at first \
         (data-protection design, SC-3)."
    );
}

fn run_promote_gate(input: &PromoteInput, write: bool) -> ExitCode {
    let taxonomy = match compile_taxonomy(&input.taxonomy) {
        Ok(taxonomy) => taxonomy,
        Err(code) => return code,
    };
    let raw = match read_form_input(&input.form) {
        Ok(raw) => zeroize::Zeroizing::new(raw),
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(1);
        }
    };
    // Say where the JSON is wrong, never what it says (red line 11).
    let value: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(value) => value,
        Err(err) => {
            eprintln!(
                "error: the form is not valid JSON (line {}, column {})",
                err.line(),
                err.column()
            );
            return ExitCode::from(1);
        }
    };
    let form = match promotion::Form::parse(&taxonomy, &value) {
        Ok(form) => form,
        Err(err) => {
            eprintln!("error: {err}");
            eprintln!("nothing was stored or appended");
            return ExitCode::from(1);
        }
    };
    let (keys, payloads) = match open_stores(&input.stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    let ledger = Ledger::open(&input.ledger);
    let gate = Gate::new(&ledger, &keys, &payloads, &taxonomy);

    if !write {
        return match gate.check(input.case_id, input.role, &form) {
            Ok(evaluation) => {
                print_assessment(&evaluation.assessment);
                if evaluation.issues.is_empty() {
                    println!("`nancy promote add` would accept this form. Nothing was written.");
                    ExitCode::SUCCESS
                } else {
                    println!("`nancy promote add` would refuse this form. The decision lacks:");
                    for issue in &evaluation.issues {
                        println!("  {issue}");
                    }
                    println!("Nothing was written.");
                    ExitCode::from(1)
                }
            }
            Err(err) => promote_refusal(&err),
        };
    }

    match gate.promote(input.case_id, input.role, &form) {
        Ok(done) => {
            let entry = &done.appended.entry;
            match done.from {
                Some(from) => println!("case {}: {from} -> promoted", input.case_id),
                None => println!("case {}: promoted", input.case_id),
            }
            print_assessment(&done.assessment);
            println!(
                "appended seq {} ({}) to {}",
                entry.seq,
                entry.event_type,
                input.ledger.display()
            );
            println!("record id: {}", done.appended.record);
            println!("head: seq {} entry_hash {}", entry.seq, entry.entry_hash);
            println!(
                "The decision, and the roles of the two people, are in the sealed record. Roles \
                 are labels: nothing here shows that two different people were involved."
            );
            ExitCode::SUCCESS
        }
        Err(err) => promote_refusal(&err),
    }
}

fn promote_refusal(err: &PromotionError) -> ExitCode {
    eprintln!("error: refused: {err}");
    if matches!(err, PromotionError::Shred(_) | PromotionError::Internal(_)) {
        return ExitCode::from(1);
    }
    eprintln!("nothing was stored or appended");
    ExitCode::from(1)
}

fn run_promote_audit(
    ledger_path: &std::path::Path,
    stores: &StoreArgs,
    taxonomy_path: &std::path::Path,
) -> ExitCode {
    let taxonomy = match compile_taxonomy(taxonomy_path) {
        Ok(taxonomy) => taxonomy,
        Err(code) => return code,
    };
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    let ledger = Ledger::open(ledger_path);
    let report = match Gate::new(&ledger, &keys, &payloads, &taxonomy).audit() {
        Ok(report) => report,
        Err(err) => return shred_failure(&err),
    };
    let with_problem = report
        .problems
        .iter()
        .map(|found| found.seq)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    println!(
        "promoted entries in the ledger: {}; backed by a valid record of the gate: {}; shredded: {}; \
         with a problem: {with_problem}",
        report.promoted, report.valid, report.shredded
    );
    if report.overrides.is_empty() {
        println!("no override or exception recorded");
    } else {
        println!("overrides and exceptions, to read at each release (red line 17):");
        for note in &report.overrides {
            let flags: Vec<&str> = note.overridden.iter().map(|flag| flag.code()).collect();
            let second = note
                .second
                .map_or("exception: no second person".to_string(), |role| {
                    role.to_string()
                });
            println!(
                "  seq {}: promoted by {}, second approver: {second}, overrode: {}",
                note.seq,
                note.proposer,
                if flags.is_empty() {
                    "nothing".to_string()
                } else {
                    flags.join(", ")
                }
            );
        }
    }
    for found in &report.problems {
        eprintln!("error: seq {}: {}", found.seq, found.problem);
    }
    if report.is_clean() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}

fn run_lifecycle_check_config(path: &std::path::Path) -> ExitCode {
    let statuses = match lifecycle_intake::read_config(path) {
        Ok(statuses) => statuses,
        Err(err) => return shred_failure(&err),
    };
    let mut problems = Vec::new();
    for status in lifecycle_intake::IntakeStatus::ALL {
        if status == lifecycle_intake::IntakeStatus::Closed {
            match lifecycle_intake::status_by_id(&statuses, lifecycle_intake::BUILT_IN_CLOSED_ID) {
                None => problems.push("no status with the id `closed`".to_string()),
                Some(closed) => {
                    for (label, _) in lifecycle_intake::CLOSURE_LABELS {
                        if lifecycle_intake::substatus_by_label_en(closed, label).is_none() {
                            problems
                                .push(format!("the closed status has no sub-status \"{label}\""));
                        }
                    }
                }
            }
        } else if lifecycle_intake::status_by_label_en(&statuses, status.label_en()).is_none() {
            problems.push(format!("no status labelled \"{}\"", status.label_en()));
        }
    }
    if problems.is_empty() {
        println!(
            "{}: {} statuses, everything the lifecycle needs is configured",
            path.display(),
            statuses.len()
        );
        return ExitCode::SUCCESS;
    }
    for problem in &problems {
        eprintln!("error: {problem}");
    }
    ExitCode::from(1)
}

fn run_lifecycle_drift(ledger_path: &std::path::Path, export_path: &std::path::Path) -> ExitCode {
    let entries = match Ledger::open(ledger_path).entries() {
        Ok(entries) => entries,
        Err(err) => return ledger_failure(&err),
    };
    let export = match lifecycle_intake::read_export(export_path) {
        Ok(export) => export,
        Err(err) => return shred_failure(&err),
    };
    let report = lifecycle::drift_report(&entries, &export);
    print!("{}", report.render());
    if report.has_drift() {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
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
        LedgerCommand::Verify {
            path,
            anchors,
            ca_file,
            untrusted,
        } => {
            let trust = ca_file.map(|ca_file| TsaTrust { ca_file, untrusted });
            run_ledger_verify(&path, anchors.as_deref(), trust.as_ref())
        }
        LedgerCommand::Anchor {
            path,
            method,
            anchors,
            proof,
        } => receipt_commands::ledger_anchor(&path, method, anchors.as_deref(), proof.as_deref()),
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

fn run_ledger_verify(
    path: &std::path::Path,
    anchors: Option<&std::path::Path>,
    trust: Option<&TsaTrust>,
) -> ExitCode {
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
    let entries = match Ledger::open(path).entries() {
        Ok(entries) => entries,
        Err(err) => return ledger_failure(&err),
    };
    match receipt_commands::verify_anchors(path, anchors, trust, &entries) {
        Err(code) => code,
        Ok(receipt_commands::AnchorOutcome::Failed) => ExitCode::from(1),
        Ok(receipt_commands::AnchorOutcome::Passed { latest }) => {
            let which = if trust.is_some() {
                "the latest anchor whose signature was checked"
            } else {
                "the latest anchor"
            };
            println!(
                "note: entries removed from the end after seq {latest}, {which}, cannot \
                 be seen. Anchor again (`nancy ledger anchor`) to move that line forward."
            );
            ExitCode::SUCCESS
        }
        Ok(receipt_commands::AnchorOutcome::NoFolder(dir)) => {
            println!(
                "note: this check cannot see entries removed from the end. Compare the head \
                 above with one you published or anchored elsewhere (no anchors found at {}; \
                 see `nancy ledger anchor --help`).",
                dir.display()
            );
            ExitCode::SUCCESS
        }
    }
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

fn run_shred(command: ShredCommand) -> ExitCode {
    match command {
        ShredCommand::Init { stores } => run_shred_init(&stores),
        ShredCommand::Add {
            ledger,
            stores,
            case_id,
            event,
            role,
            payload_file,
        } => run_shred_add(&ledger, &stores, case_id, event, role, &payload_file),
        ShredCommand::Check {
            ledger,
            stores,
            record_id,
        } => run_shred_check(&ledger, &stores, &record_id),
        ShredCommand::Record {
            ledger,
            stores,
            record_id,
            role,
        } => run_shred_record(&ledger, &stores, &record_id, role),
        ShredCommand::Replay { ledger, stores } => run_shred_replay(&ledger, &stores),
        ShredCommand::RotateKek {
            ledger,
            stores,
            new_keystore,
            new_kek,
        } => run_shred_rotate(&ledger, &stores, &new_keystore, &new_kek),
        ShredCommand::Demo => match shred::demo::run(&mut std::io::stdout()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("error: {err}");
                ExitCode::from(1)
            }
        },
    }
}

fn shred_failure(err: &dyn std::fmt::Display) -> ExitCode {
    eprintln!("error: {err}");
    ExitCode::from(1)
}

/// Open the key store (with its KEK) and the payload store.
fn open_stores(stores: &StoreArgs) -> Result<(KeyStore, PayloadStore), ShredError> {
    // Red line 15: a KEK inside a store travels with every backup of it.
    if [&stores.keystore, &stores.payloads]
        .iter()
        .any(|dir| shred::rotate::is_inside(&stores.kek, dir))
    {
        return Err(ShredError::KekInsideStore);
    }
    let kek = shred::Kek::load(&stores.kek).map_err(|err| {
        ShredError::Keys(shred::KeyStoreError::Io {
            action: "use the KEK file",
            source: std::io::Error::other(err.to_string()),
        })
    })?;
    let keys = KeyStore::open(&stores.keystore, kek)?;
    let payloads = PayloadStore::open(&stores.payloads)?;
    Ok((keys, payloads))
}

fn run_shred_init(stores: &StoreArgs) -> ExitCode {
    for path in [&stores.kek, &stores.keystore, &stores.payloads] {
        if path.exists() {
            eprintln!(
                "error: {} already exists; nothing was created or changed",
                path.display()
            );
            return ExitCode::from(1);
        }
    }
    // Name the problem, instead of the bare "No such file or directory" a later step would give.
    for (what, path) in [
        ("the KEK file", &stores.kek),
        ("the key store", &stores.keystore),
        ("the payload store", &stores.payloads),
    ] {
        let parent = path.parent().filter(|p| !p.as_os_str().is_empty());
        if let Some(parent) = parent.filter(|parent| !parent.is_dir()) {
            eprintln!(
                "error: the directory for {what} does not exist: {}; create it first, \
                 nothing was created or changed",
                parent.display()
            );
            return ExitCode::from(1);
        }
    }
    let kek = match shred::Kek::create(&stores.kek) {
        Ok(kek) => kek,
        Err(err) => return shred_failure(&err),
    };
    if let Err(err) = KeyStore::create(&stores.keystore, kek) {
        return shred_failure(&err);
    }
    if let Err(err) = PayloadStore::create(&stores.payloads) {
        return shred_failure(&err);
    }
    println!("KEK file:      {}", stores.kek.display());
    println!("key store:     {}", stores.keystore.display());
    println!("payload store: {}", stores.payloads.display());
    println!(
        "Keep the KEK file apart from every backup of the key store and the payload store, and \
         back it up separately: without it every record is unreadable. Keep all three out of git."
    );
    ExitCode::SUCCESS
}

/// Read the payload from a file, or from standard input for `-`, refusing anything larger than a
/// payload can be.
fn read_payload_input(path: &std::path::Path) -> Result<Vec<u8>, String> {
    use std::io::Read;

    let limit = (shred::crypto::MAX_PLAINTEXT_LEN as u64) + 1;
    let mut raw = Vec::new();
    let read = if path == std::path::Path::new("-") {
        std::io::stdin().lock().take(limit).read_to_end(&mut raw)
    } else {
        std::fs::File::open(path).and_then(|file| file.take(limit).read_to_end(&mut raw))
    };
    read.map_err(|err| format!("cannot read the payload: {err}"))?;
    if raw.len() as u64 >= limit {
        return Err(format!(
            "the payload is larger than {} bytes; Nancy stores small structured records, not files",
            shred::crypto::MAX_PLAINTEXT_LEN
        ));
    }
    Ok(raw)
}

fn run_shred_add(
    ledger_path: &std::path::Path,
    stores: &StoreArgs,
    case_id: CaseId,
    event: EventType,
    role: ActorRole,
    payload_file: &std::path::Path,
) -> ExitCode {
    let raw = match read_payload_input(payload_file) {
        Ok(raw) => zeroize::Zeroizing::new(raw),
        Err(message) => {
            eprintln!("error: {message}");
            return ExitCode::from(1);
        }
    };
    // Say where the JSON is wrong, never what it says (red line 11).
    let payload: serde_json::Value = match serde_json::from_slice(&raw) {
        Ok(value) => value,
        Err(err) => {
            eprintln!(
                "error: the payload is not valid JSON (line {}, column {})",
                err.line(),
                err.column()
            );
            return ExitCode::from(1);
        }
    };
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    let ledger = Ledger::open(ledger_path);
    match shred::append_with_payload(&ledger, &keys, &payloads, case_id, event, role, &payload) {
        Ok(added) => {
            println!(
                "appended seq {} ({}) to {}",
                added.entry.seq,
                added.entry.event_type,
                ledger_path.display()
            );
            println!("record id: {}", added.record);
            println!(
                "head: seq {} entry_hash {}",
                added.entry.seq, added.entry.entry_hash
            );
            ExitCode::SUCCESS
        }
        Err(err) => shred_failure(&err),
    }
}

fn run_shred_check(
    ledger_path: &std::path::Path,
    stores: &StoreArgs,
    record_id: &RecordId,
) -> ExitCode {
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    match shred::read_payload(&Ledger::open(ledger_path), &keys, &payloads, record_id) {
        Ok(payload) => {
            println!(
                "record {record_id}: decrypts, and its commitment matches the ledger ({} bytes; \
                 the content is not printed)",
                payload.as_bytes().len()
            );
            ExitCode::SUCCESS
        }
        Err(err) => shred_failure(&err),
    }
}

fn run_shred_record(
    ledger_path: &std::path::Path,
    stores: &StoreArgs,
    record_id: &RecordId,
    role: ActorRole,
) -> ExitCode {
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    let ledger = Ledger::open(ledger_path);
    match shred::shred_record(&ledger, &keys, &payloads, record_id, role) {
        Ok(done) => {
            match (&done.ledger_entry, done.destroyed_now) {
                (Some(entry), true) => println!(
                    "record {record_id} shredded: key, salt and ciphertext destroyed; \
                     ledger seq {} (record_shredded) appended",
                    entry.seq
                ),
                (Some(entry), false) => println!(
                    "record {record_id} was already destroyed; the missing ledger entry was \
                     appended (seq {}, record_shredded)",
                    entry.seq
                ),
                (None, true) => println!(
                    "record {record_id}: leftover key or ciphertext destroyed; the ledger \
                     already recorded the shred at seq {}",
                    done.recorded_at_seq
                ),
                (None, false) => println!(
                    "record {record_id} was already shredded (ledger seq {}); nothing changed",
                    done.recorded_at_seq
                ),
            }
            println!(
                "note: this is crypto-shredding, not legal deletion, and copies outside Nancy are \
                 not touched. See docs/security/shredding-limits.md."
            );
            ExitCode::SUCCESS
        }
        Err(err) => shred_failure(&err),
    }
}

fn run_shred_replay(ledger_path: &std::path::Path, stores: &StoreArgs) -> ExitCode {
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    match shred::replay_shredded(&Ledger::open(ledger_path), &keys, &payloads) {
        Ok(report) => {
            println!(
                "{} record_shredded events in the ledger: {} keys and {} ciphertexts that had \
                 come back were destroyed again",
                report.shred_events, report.keys_destroyed, report.ciphertexts_deleted
            );
            ExitCode::SUCCESS
        }
        Err(err) => shred_failure(&err),
    }
}

fn run_shred_rotate(
    ledger_path: &std::path::Path,
    stores: &StoreArgs,
    new_keystore: &std::path::Path,
    new_kek: &std::path::Path,
) -> ExitCode {
    let (keys, payloads) = match open_stores(stores) {
        Ok(opened) => opened,
        Err(err) => return shred_failure(&err),
    };
    if shred::rotate::is_inside(new_kek, payloads.path()) {
        return shred_failure(&shred::RotateError::KekInsideStore);
    }
    match shred::rotate_kek(&Ledger::open(ledger_path), &keys, new_keystore, new_kek) {
        Ok(done) => {
            println!(
                "{} records now have their keys under the new KEK; {} shredded records carried \
                 as markers only",
                done.carried, done.shredded
            );
            if done.left_behind > 0 {
                println!(
                    "{} keys the ledger says were shredded were still in the old store and were \
                     not carried over",
                    done.left_behind
                );
            }
            if done.unrecorded > 0 {
                println!(
                    "warning: {} carried keys have no entry in this ledger (an interrupted add, \
                     or a ledger older than the store): find out which before destroying anything",
                    done.unrecorded
                );
            }
            if done.other_files > 0 {
                println!(
                    "warning: {} files in the old store are not key store files and were not \
                     copied: look at them before destroying it",
                    done.other_files
                );
            }
            println!("new key store: {}", new_keystore.display());
            println!("new KEK file:  {}", new_kek.display());
            println!(
                "the old key store {} is retired, not destroyed. Check records with the new one, \
                 give the second custodian a copy of the new KEK, then destroy the old KEK and \
                 every copy and backup of the old key store. Until then the old copies still open \
                 every record, shredded ones included if a backup holds them.",
                stores.keystore.display()
            );
            ExitCode::SUCCESS
        }
        Err(err) => shred_failure(&err),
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

/// Check the crosswalks and summarise each target. Problems go to stderr, one per line.
fn run_crosswalk_check(path: &std::path::Path) -> ExitCode {
    let report = crosswalk::check(path);
    if !report.is_ok() {
        for issue in &report.issues {
            eprintln!("error: {issue}");
        }
        let count = report.issues.len();
        eprintln!(
            "{count} problem{} found in {}",
            if count == 1 { "" } else { "s" },
            path.display()
        );
        return ExitCode::from(1);
    }
    println!(
        "crosswalks at {}: {} targets, no problems found",
        path.display(),
        report.targets.len()
    );
    for target in &report.targets {
        if target.state == crosswalk::State::Pending {
            println!(
                "{}: pending, nothing mapped. {}",
                target.target,
                target.pending_reason.as_deref().unwrap_or_default()
            );
            continue;
        }
        let relations: Vec<String> = crosswalk::Relation::ALL
            .iter()
            .map(|relation| {
                let count = target.relations.get(relation).copied().unwrap_or(0);
                format!("{} {count}", relation.as_str())
            })
            .collect();
        println!(
            "{}: {} mappings ({}), {} extension axes, {} elements in the target list",
            target.target,
            target.mappings(),
            relations.join(", "),
            target.extensions.len(),
            target.elements
        );
        if !target.mandatory_without_source.is_empty() {
            println!(
                "note: {}: mandatory elements with no Nancy source: {}",
                target.target,
                target.mandatory_without_source.join(", ")
            );
        }
        if target.secondary_list {
            println!(
                "note: {}: the target list comes from a secondary source; check it against the \
                 original",
                target.target
            );
        }
    }
    println!(
        "This checks ids against local copies. It does not show that a copy is current or that a \
         mapping is right."
    );
    ExitCode::SUCCESS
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
    fn parses_taxonomy_crosswalk_check_with_default_path() {
        let cli = Cli::try_parse_from(["nancy", "taxonomy", "crosswalk-check"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Taxonomy(TaxonomyArgs {
                command: TaxonomyCommand::CrosswalkCheck {
                    path: PathBuf::from("taxonomy/v0")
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
    const CASE: &str = "9f2c1b7a-3d4e-4a5b-8c6d-7e8f9a0b1c2d";

    #[test]
    fn parses_shred_record_with_the_default_role() {
        let cli = Cli::try_parse_from([
            "nancy",
            "shred",
            "record",
            "case.ledger.jsonl",
            "--keystore",
            "k",
            "--payloads",
            "p",
            "--kek",
            "kek",
            "--record-id",
            &format!("{CASE}:3"),
        ])
        .unwrap();
        let Command::Shred(ShredArgs {
            command: ShredCommand::Record {
                record_id, role, ..
            },
        }) = cli.command
        else {
            panic!("not a shred record command");
        };
        assert_eq!(record_id.seq(), 3);
        assert_eq!(role, ActorRole::Custodian);
    }

    #[test]
    fn shred_commands_need_all_three_store_paths() {
        assert!(Cli::try_parse_from([
            "nancy",
            "shred",
            "init",
            "--keystore",
            "k",
            "--payloads",
            "p"
        ])
        .is_err());
        assert!(Cli::try_parse_from([
            "nancy",
            "shred",
            "init",
            "--keystore",
            "k",
            "--payloads",
            "p",
            "--kek",
            "kek"
        ])
        .is_ok());
    }

    #[test]
    fn a_bad_record_id_is_refused_with_an_example() {
        let err = Cli::try_parse_from([
            "nancy",
            "shred",
            "check",
            "l.jsonl",
            "--keystore",
            "k",
            "--payloads",
            "p",
            "--kek",
            "kek",
            "--record-id",
            "3",
        ])
        .unwrap_err();
        assert!(err.to_string().contains("a record id is"));
    }

    #[test]
    fn parses_shred_demo() {
        let cli = Cli::try_parse_from(["nancy", "shred", "demo"]).unwrap();
        assert_eq!(
            cli.command,
            Command::Shred(ShredArgs {
                command: ShredCommand::Demo
            })
        );
    }

    #[test]
    fn shred_without_subcommand_is_an_error() {
        assert!(Cli::try_parse_from(["nancy", "shred"]).is_err());
    }
}
