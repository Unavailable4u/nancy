// SPDX-License-Identifier: AGPL-3.0-or-later
//! The intake tool's side of the lifecycle: GlobaLeaks submission statuses, and the status export
//! the drift report reads (Patch 12, ADR-0008).
//!
//! **Counts, never reports.** The drift report compares how many reports sit in each status with
//! how many ledger cases are expected to. It never needs to know *which* report is which case, and
//! it must not (red line 9, threat I4): a table that mapped one to the other would undo the intake
//! tool's identity separation. So the export has no field that can hold a report id, a receipt, a
//! user or a case id, and a file with any other field is refused.
//!
//! The shapes follow GlobaLeaks' own tables (`submissionstatus`: `id`, `label` as a language map,
//! `order`, `tip_timetolive`; `submissionsubstatus`: the same plus `submissionstatus_id`), read in
//! the GlobaLeaks source on 2026-12-02. **They were not produced by a running instance.**
//! The files are Nancy's own format, written by a person (or a script the custodian controls)
//! inside the intake tool's environment. See `deploy/globaleaks/README.md`.

use std::collections::BTreeMap;
use std::fmt;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use serde::Deserialize;

use crate::ledger::Timestamp;

/// `format` of a file that holds only the status configuration (`deploy/globaleaks/`).
pub const CONFIG_FORMAT: &str = "nancy-globaleaks-statuses";
/// `format` of an export that also holds `as_of` and per-status report counts.
pub const EXPORT_FORMAT: &str = "nancy-globaleaks-status-export";
/// The only version of both formats.
pub const FORMAT_VERSION: u64 = 1;
/// The id GlobaLeaks gives its built-in "closed" status (a plain value, not a generated UUID).
pub const BUILT_IN_CLOSED_ID: &str = "closed";
/// The largest status file that is read. A real one is a few kilobytes.
pub const MAX_FILE_LEN: u64 = 1 << 20;

/// The statuses Nancy configures in the intake tool: one per internal step, plus the built-in
/// `closed`. There is **no** status for an external step: the intake tool cannot see those, and a
/// status for them would invite its screen to become the record of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum IntakeStatus {
    Reported,
    Triaged,
    LegalRouteChosen,
    RequestSent,
    /// The built-in status. Nancy's own closures are told apart by sub-status ([`CLOSURE_LABELS`]).
    Closed,
}

impl IntakeStatus {
    pub const ALL: [IntakeStatus; 5] = [
        IntakeStatus::Reported,
        IntakeStatus::Triaged,
        IntakeStatus::LegalRouteChosen,
        IntakeStatus::RequestSent,
        IntakeStatus::Closed,
    ];

    /// A short machine name, used in reports.
    pub fn name(self) -> &'static str {
        match self {
            IntakeStatus::Reported => "reported",
            IntakeStatus::Triaged => "triaged",
            IntakeStatus::LegalRouteChosen => "legal_route_chosen",
            IntakeStatus::RequestSent => "request_sent",
            IntakeStatus::Closed => "closed",
        }
    }

    /// The English label the status carries in the intake tool. The drift report finds Nancy's
    /// statuses by this label (the intake tool keeps no other field to mark them with).
    pub fn label_en(self) -> &'static str {
        match self {
            IntakeStatus::Reported => "Reported",
            IntakeStatus::Triaged => "Triaged",
            IntakeStatus::LegalRouteChosen => "Legal route chosen",
            IntakeStatus::RequestSent => "Request sent",
            IntakeStatus::Closed => "Closed",
        }
    }

    /// The Spanish label. Awaiting a native reviewer, like the rest of the Spanish text.
    pub fn label_es(self) -> &'static str {
        match self {
            IntakeStatus::Reported => "Reportado",
            IntakeStatus::Triaged => "Evaluado",
            IntakeStatus::LegalRouteChosen => "Vía legal elegida",
            IntakeStatus::RequestSent => "Solicitud enviada",
            IntakeStatus::Closed => "Cerrado",
        }
    }
}

/// The sub-statuses of the built-in `closed` status that mark a report as closed **by Nancy**
/// (English, Spanish). A report closed for any other reason carries none of them, so it is not
/// counted. Reasons for closing stay in the intake tool; the ledger records only that the case
/// closed.
pub const CLOSURE_LABELS: [(&str, &str); 4] = [
    ("Nancy: tracking complete", "Nancy: seguimiento completo"),
    (
        "Nancy: withdrawn by the reporter",
        "Nancy: retirado por quien reportó",
    ),
    ("Nancy: out of scope", "Nancy: fuera de alcance"),
    ("Nancy: could not proceed", "Nancy: no se pudo avanzar"),
];

/// A status as the intake tool keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    /// A generated UUID, or `closed` for the built-in one. A configuration id, not a report id.
    pub id: String,
    /// Label by language code, for example `{"en": "Triaged", "es": "Evaluado"}`.
    pub label: BTreeMap<String, String>,
    pub order: i64,
    /// GlobaLeaks keeps this on a status as well as on a sub-status. Optional here: Nancy's own
    /// statuses leave it out. What it does was **not** verified; see the README.
    #[serde(default)]
    pub tip_timetolive: Option<i64>,
    #[serde(default)]
    pub substatuses: Vec<SubStatus>,
}

/// A sub-status as the intake tool keeps it.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SubStatus {
    pub id: String,
    pub label: BTreeMap<String, String>,
    pub order: i64,
    /// How long the intake tool keeps a report in this sub-status. The GlobaLeaks validator
    /// accepts -1 and above. What each value does was **not** verified; see the README.
    pub tip_timetolive: i64,
}

/// How many reports the intake tool shows in a status (and sub-status). A number, nothing else.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Count {
    /// A status id from `statuses`.
    pub status: String,
    /// A sub-status id of that status, or absent for reports in the status with no sub-status.
    #[serde(default)]
    pub substatus: Option<String>,
    pub reports: u64,
}

/// A parsed status export: the configuration, when it was taken, and the counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Export {
    /// The moment the counts were read. Ledger entries after it are not compared with them.
    pub as_of: Timestamp,
    pub statuses: Vec<Status>,
    pub counts: Vec<Count>,
}

impl Export {
    /// Reports in a status, over all its sub-statuses.
    pub fn reports_in_status(&self, status_id: &str) -> u64 {
        self.counts
            .iter()
            .filter(|count| count.status == status_id)
            .map(|count| count.reports)
            .sum()
    }

    /// Reports in one sub-status of a status.
    pub fn reports_in_substatus(&self, status_id: &str, substatus_id: &str) -> u64 {
        self.counts
            .iter()
            .filter(|count| {
                count.status == status_id && count.substatus.as_deref() == Some(substatus_id)
            })
            .map(|count| count.reports)
            .sum()
    }
}

/// The status with this English label, if the configuration has one. Labels are unique after
/// parsing, so there is at most one.
pub fn status_by_label_en<'a>(statuses: &'a [Status], label: &str) -> Option<&'a Status> {
    statuses
        .iter()
        .find(|status| status.label.get("en").map(String::as_str) == Some(label))
}

/// The status with this id.
pub fn status_by_id<'a>(statuses: &'a [Status], id: &str) -> Option<&'a Status> {
    statuses.iter().find(|status| status.id == id)
}

/// The sub-status with this English label.
pub fn substatus_by_label_en<'a>(status: &'a Status, label: &str) -> Option<&'a SubStatus> {
    status
        .substatuses
        .iter()
        .find(|sub| sub.label.get("en").map(String::as_str) == Some(label))
}

/// Why a status file was refused. Messages name the rule, never a value from the file.
#[derive(Debug)]
pub enum ExportError {
    Io {
        action: &'static str,
        source: io::Error,
    },
    TooLarge,
    /// Not valid JSON, not valid UTF-8, a wrong type, or a field Nancy's format does not have.
    Parse(String),
    /// `format` is not the one this command reads.
    WrongFormat {
        expected: &'static str,
    },
    UnsupportedVersion,
    /// A rule of the format is broken; the text says which.
    Invalid(String),
}

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExportError::Io { action, source } => write!(f, "cannot {action}: {source}"),
            ExportError::TooLarge => write!(
                f,
                "the status file is larger than {MAX_FILE_LEN} bytes; a real one is a few kilobytes"
            ),
            ExportError::Parse(message) => write!(f, "the status file is not valid: {message}"),
            ExportError::WrongFormat { expected } => {
                write!(f, "the status file's `format` must be \"{expected}\"")
            }
            ExportError::UnsupportedVersion => {
                write!(
                    f,
                    "the status file's `format_version` must be {FORMAT_VERSION}"
                )
            }
            ExportError::Invalid(message) => write!(f, "the status file is not valid: {message}"),
        }
    }
}

impl std::error::Error for ExportError {}

fn invalid(message: impl Into<String>) -> ExportError {
    ExportError::Invalid(message.into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    format: String,
    format_version: u64,
    #[serde(default)]
    as_of: Option<String>,
    statuses: Vec<Status>,
    #[serde(default)]
    counts: Option<Vec<Count>>,
}

/// What went wrong while reading the JSON, by position and kind. The parser's own message is not
/// passed on: for a wrong type it quotes the offending value, and a value in the wrong place could
/// be exactly the kind of thing that must not reach a log (red line 11).
fn parse_message(err: &serde_json::Error) -> String {
    use serde_json::error::Category;
    let what = match err.classify() {
        Category::Io => "could not be read",
        Category::Syntax => "is not valid JSON",
        Category::Eof => "ends too early",
        Category::Data if err.to_string().starts_with("unknown field") => {
            "has a field this format does not have (it has no place for report ids, receipts, \
             user ids or case ids)"
        }
        Category::Data => "has a missing field, a field of the wrong type or a value out of range",
    };
    format!("line {}, column {} {what}", err.line(), err.column())
}

fn parse_raw(text: &str, expected: &'static str) -> Result<Raw, ExportError> {
    let raw: Raw =
        serde_json::from_str(text).map_err(|err| ExportError::Parse(parse_message(&err)))?;
    if raw.format != expected {
        return Err(ExportError::WrongFormat { expected });
    }
    if raw.format_version != FORMAT_VERSION {
        return Err(ExportError::UnsupportedVersion);
    }
    check_statuses(&raw.statuses)?;
    Ok(raw)
}

/// Parse a configuration file (`format` = [`CONFIG_FORMAT`]): statuses only, no counts.
pub fn parse_config(text: &str) -> Result<Vec<Status>, ExportError> {
    let raw = parse_raw(text, CONFIG_FORMAT)?;
    if raw.as_of.is_some() || raw.counts.is_some() {
        return Err(invalid(
            "a configuration file has no `as_of` and no `counts`; those belong in an export",
        ));
    }
    Ok(raw.statuses)
}

/// Parse an export (`format` = [`EXPORT_FORMAT`]): the configuration, `as_of` and `counts`.
pub fn parse_export(text: &str) -> Result<Export, ExportError> {
    let raw = parse_raw(text, EXPORT_FORMAT)?;
    let as_of: Timestamp = raw
        .as_of
        .ok_or_else(|| invalid("an export needs `as_of`, the UTC time the counts were read"))?
        .parse()
        .map_err(|_| invalid("`as_of` is not a UTC time like 2026-12-01T09:30:00Z"))?;
    let counts = raw.counts.ok_or_else(|| {
        invalid("an export needs `counts` (an empty list if there are no reports)")
    })?;
    check_counts(&raw.statuses, &counts)?;
    Ok(Export {
        as_of,
        statuses: raw.statuses,
        counts,
    })
}

/// Read a file and parse it as an export, refusing one larger than [`MAX_FILE_LEN`].
pub fn read_export(path: &Path) -> Result<Export, ExportError> {
    parse_export(&read_text(path)?)
}

/// Read a file and parse it as a configuration.
pub fn read_config(path: &Path) -> Result<Vec<Status>, ExportError> {
    parse_config(&read_text(path)?)
}

fn read_text(path: &Path) -> Result<String, ExportError> {
    let io_err = |action| move |source| ExportError::Io { action, source };
    let file = File::open(path).map_err(io_err("open the status file"))?;
    let mut bytes = Vec::new();
    file.take(MAX_FILE_LEN + 1)
        .read_to_end(&mut bytes)
        .map_err(io_err("read the status file"))?;
    if bytes.len() as u64 > MAX_FILE_LEN {
        return Err(ExportError::TooLarge);
    }
    String::from_utf8(bytes).map_err(|_| ExportError::Parse("the file is not valid UTF-8".into()))
}

fn id_ok(id: &str) -> bool {
    (1..=36).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn check_label(label: &BTreeMap<String, String>, what: &str) -> Result<(), ExportError> {
    match label.get("en") {
        Some(en) if !en.trim().is_empty() => {}
        _ => return Err(invalid(format!("a {what} has no English label"))),
    }
    for (language, text) in label {
        let language_ok = (2..=8).contains(&language.len())
            && language
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        if !language_ok {
            return Err(invalid(format!("a {what} label has a bad language code")));
        }
        if text.trim().is_empty() || text.chars().count() > 200 {
            return Err(invalid(format!(
                "a {what} label is empty or longer than 200 characters"
            )));
        }
    }
    Ok(())
}

fn check_statuses(statuses: &[Status]) -> Result<(), ExportError> {
    if statuses.is_empty() {
        return Err(invalid("`statuses` is empty"));
    }
    let mut ids: Vec<&str> = Vec::new();
    let mut labels: Vec<&str> = Vec::new();
    for status in statuses {
        if !id_ok(&status.id) {
            return Err(invalid(
                "a status id must be 1 to 36 letters, digits, hyphens or underscores",
            ));
        }
        check_label(&status.label, "status")?;
        if status.tip_timetolive.is_some_and(|ttl| ttl < -1) {
            return Err(invalid(
                "`tip_timetolive` must be -1 or more (the intake tool refuses less)",
            ));
        }
        let en = status.label["en"].as_str();
        if labels.contains(&en) {
            return Err(invalid(
                "two statuses have the same English label, so Nancy's statuses could not be told apart",
            ));
        }
        labels.push(en);
        if ids.contains(&status.id.as_str()) {
            return Err(invalid("a status or sub-status id appears twice"));
        }
        ids.push(&status.id);

        let mut sub_labels: Vec<&str> = Vec::new();
        for sub in &status.substatuses {
            if !id_ok(&sub.id) {
                return Err(invalid(
                    "a sub-status id must be 1 to 36 letters, digits, hyphens or underscores",
                ));
            }
            check_label(&sub.label, "sub-status")?;
            if sub.tip_timetolive < -1 {
                return Err(invalid(
                    "`tip_timetolive` must be -1 or more (the intake tool refuses less)",
                ));
            }
            let en = sub.label["en"].as_str();
            if sub_labels.contains(&en) {
                return Err(invalid(
                    "two sub-statuses of one status have the same English label",
                ));
            }
            sub_labels.push(en);
            if ids.contains(&sub.id.as_str()) {
                return Err(invalid("a status or sub-status id appears twice"));
            }
            ids.push(&sub.id);
        }
    }
    Ok(())
}

fn check_counts(statuses: &[Status], counts: &[Count]) -> Result<(), ExportError> {
    let mut seen: Vec<(&str, Option<&str>)> = Vec::new();
    for count in counts {
        let status = status_by_id(statuses, &count.status)
            .ok_or_else(|| invalid("a count refers to a status that is not in `statuses`"))?;
        if let Some(sub_id) = &count.substatus {
            if !status.substatuses.iter().any(|sub| &sub.id == sub_id) {
                return Err(invalid(
                    "a count refers to a sub-status that does not belong to its status",
                ));
            }
        }
        let key = (count.status.as_str(), count.substatus.as_deref());
        if seen.contains(&key) {
            return Err(invalid(
                "two counts name the same status and sub-status; give one number for each",
            ));
        }
        seen.push(key);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONFIG: &str = r#"{
      "format": "nancy-globaleaks-statuses", "format_version": 1,
      "statuses": [
        {"id": "11111111-1111-4111-8111-111111111111", "label": {"en": "Reported"}, "order": 1},
        {"id": "closed", "label": {"en": "Closed"}, "order": 2, "substatuses": [
          {"id": "22222222-2222-4222-8222-222222222222", "label": {"en": "Nancy: tracking complete"},
           "order": 1, "tip_timetolive": 0}
        ]}
      ]
    }"#;

    fn export_with(counts: &str) -> String {
        format!(
            r#"{{
              "format": "nancy-globaleaks-status-export", "format_version": 1,
              "as_of": "2026-12-01T09:30:00Z",
              "statuses": [
                {{"id": "11111111-1111-4111-8111-111111111111", "label": {{"en": "Reported"}}, "order": 1}},
                {{"id": "closed", "label": {{"en": "Closed"}}, "order": 2, "substatuses": [
                  {{"id": "22222222-2222-4222-8222-222222222222", "label": {{"en": "Nancy: tracking complete"}},
                    "order": 1, "tip_timetolive": 0}}
                ]}}
              ],
              "counts": {counts}
            }}"#
        )
    }

    #[test]
    fn a_configuration_parses() {
        let statuses = parse_config(CONFIG).unwrap();
        assert_eq!(statuses.len(), 2);
        assert!(status_by_label_en(&statuses, "Reported").is_some());
        assert!(status_by_id(&statuses, BUILT_IN_CLOSED_ID).is_some());
        let closed = status_by_id(&statuses, "closed").unwrap();
        assert!(substatus_by_label_en(closed, CLOSURE_LABELS[0].0).is_some());
    }

    #[test]
    fn an_export_parses_and_sums_counts() {
        let export = parse_export(&export_with(
            r#"[{"status": "11111111-1111-4111-8111-111111111111", "reports": 3},
                {"status": "closed", "substatus": "22222222-2222-4222-8222-222222222222", "reports": 2},
                {"status": "closed", "reports": 5}]"#,
        ))
        .unwrap();
        assert_eq!(export.as_of.to_string(), "2026-12-01T09:30:00Z");
        assert_eq!(
            export.reports_in_status("11111111-1111-4111-8111-111111111111"),
            3
        );
        assert_eq!(export.reports_in_status("closed"), 7);
        assert_eq!(
            export.reports_in_substatus("closed", "22222222-2222-4222-8222-222222222222"),
            2
        );
    }

    #[test]
    fn the_two_formats_are_not_interchangeable() {
        assert!(matches!(
            parse_export(CONFIG),
            Err(ExportError::WrongFormat { .. })
        ));
        assert!(matches!(
            parse_config(&export_with("[]")),
            Err(ExportError::WrongFormat { .. })
        ));
    }

    /// Red line 9: nothing that identifies a report, a receipt, a user or a case fits.
    #[test]
    fn a_field_that_could_hold_an_identifier_is_refused() {
        for field in [
            r#""report_id": "x""#,
            r#""receipt": "x""#,
            r#""user_id": "x""#,
            r#""case_id": "9f2c1b7a-3d4e-4a5b-8c6d-7e8f9a0b1c2d""#,
        ] {
            let in_count = export_with(&format!(
                r#"[{{"status": "closed", "reports": 1, {field}}}]"#
            ));
            assert!(
                matches!(parse_export(&in_count), Err(ExportError::Parse(_))),
                "{field}"
            );
            let at_top = export_with("[]").replacen('{', &format!("{{{field},"), 1);
            assert!(
                matches!(parse_export(&at_top), Err(ExportError::Parse(_))),
                "{field}"
            );
        }
    }

    /// A value in the wrong place must never be echoed back, whether the parser objects to the
    /// field, to the value's type, or to the syntax around it (red line 11).
    #[test]
    fn error_messages_never_echo_a_value_from_the_file() {
        let secret = "SECRET-VALUE-123";
        let texts = [
            export_with(&format!(
                r#"[{{"status": "closed", "reports": 1, "receipt": "{secret}"}}]"#
            )),
            export_with(&format!(
                r#"[{{"status": "closed", "reports": "{secret}"}}]"#
            )),
            export_with(&format!(r#"[{{"status": "{secret}", "reports": 1}}]"#)),
            export_with(&format!(
                r#"[{{"status": "closed", "reports": 1}}], "{secret}": 1"#
            )),
            format!(r#"{{"format": "{secret}", "format_version": 1, "statuses": []}}"#),
            format!(r#"{{"format": "nancy-globaleaks-status-export", "{secret}" }}"#),
        ];
        for text in texts {
            let message = parse_export(&text).unwrap_err().to_string();
            assert!(!message.contains(secret), "{message}");
        }
    }

    #[test]
    fn rule_breaks_are_refused() {
        let same_label = export_with("[]").replace(
            "\"closed\", \"label\": {\"en\": \"Closed\"}",
            "\"closed\", \"label\": {\"en\": \"Reported\"}",
        );
        let cases: Vec<(String, &str)> = vec![
            (
                export_with("[]").replace("\"as_of\": \"2026-12-01T09:30:00Z\",", ""),
                "as_of",
            ),
            (
                export_with("[]").replace("2026-12-01T09:30:00Z", "yesterday"),
                "as_of",
            ),
            (
                export_with("[]").replace("\"format_version\": 1", "\"format_version\": 2"),
                "format_version",
            ),
            (
                export_with("[]").replace("\"en\": \"Reported\"", "\"es\": \"Reportado\""),
                "English label",
            ),
            (same_label, "same English label"),
            (
                export_with(r#"[{"status": "nope", "reports": 1}]"#),
                "not in `statuses`",
            ),
            (
                export_with(r#"[{"status": "closed", "substatus": "zzz", "reports": 1}]"#),
                "does not belong",
            ),
            (
                export_with(
                    r#"[{"status": "closed", "reports": 1}, {"status": "closed", "reports": 2}]"#,
                ),
                "same status",
            ),
            (
                export_with(r#"[{"status": "closed", "reports": -1}]"#),
                "wrong type or a value out of range",
            ),
            (
                export_with(r#"[{"status": "closed", "reports": 1.5}]"#),
                "wrong type or a value out of range",
            ),
            (
                export_with("[]").replace("\"tip_timetolive\": 0", "\"tip_timetolive\": -2"),
                "tip_timetolive",
            ),
        ];
        for (text, fragment) in cases {
            let message = parse_export(&text).unwrap_err().to_string();
            assert!(
                message.contains(fragment),
                "wanted `{fragment}` in: {message}"
            );
        }
    }

    #[test]
    fn a_configuration_with_counts_is_refused() {
        let with_counts = CONFIG.replace("\"statuses\"", "\"counts\": [], \"statuses\"");
        assert!(parse_config(&with_counts)
            .unwrap_err()
            .to_string()
            .contains("no `as_of`"));
    }

    #[test]
    fn status_labels_are_what_the_drift_report_looks_for() {
        for status in IntakeStatus::ALL {
            assert!(!status.label_en().is_empty());
            assert!(!status.label_es().is_empty());
        }
        let mut names: Vec<&str> = IntakeStatus::ALL.iter().map(|s| s.name()).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), IntakeStatus::ALL.len());
    }

    #[test]
    fn an_oversized_file_is_refused_without_being_parsed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("big.json");
        std::fs::write(&path, vec![b' '; MAX_FILE_LEN as usize + 1]).unwrap();
        assert!(matches!(read_export(&path), Err(ExportError::TooLarge)));
    }
}
