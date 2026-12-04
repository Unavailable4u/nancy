// SPDX-License-Identifier: AGPL-3.0-or-later
//! The consistency report: the ledger's view of the cases against the intake tool's status export
//! (Patch 12 step 6, ADR-0008).
//!
//! **The rule it checks.** The ledger is the source of truth for every step it records. The
//! intake tool shows only the internal steps, as a convenience for the people working in it. For
//! each status the tool has, the number of reports it shows must equal the number of ledger cases
//! expected to be there ([`State::intake_status`]). A difference is *drift*: someone changed one
//! side and not the other, or a step was written outside the tools that keep them together.
//!
//! **What it deliberately cannot do.** It compares counts, never reports: there is no mapping
//! between a report and a case, and there must not be one (red line 9, threat I4). So it cannot
//! show that two cases swapped places, or which report is out of step. When it finds drift, a
//! person with access to the intake tool looks for the cause there. A pair of opposite mistakes
//! hides itself, and the report says so.

use std::fmt::Write as _;

use super::intake::{
    status_by_id, status_by_label_en, substatus_by_label_en, Export, IntakeStatus,
    BUILT_IN_CLOSED_ID, CLOSURE_LABELS,
};
use super::record::{replay_until, Violation};
use super::state::State;
use crate::ledger::{Entry, EventType, Timestamp};

/// One status, compared.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub status: IntakeStatus,
    /// Ledger cases expected to be in this status.
    pub ledger: u64,
    /// Reports the intake tool shows in it. `None` if the status is not configured there, so
    /// there is nothing to compare.
    pub intake: Option<u64>,
}

impl Row {
    /// `true` when both sides have a number and the numbers are equal.
    pub fn agrees(&self) -> bool {
        self.intake == Some(self.ledger)
    }
}

/// The result of comparing a ledger with a status export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriftReport {
    /// The moment the intake counts were read. Ledger entries stamped later are not compared.
    pub as_of: Timestamp,
    pub rows: Vec<Row>,
    /// Ledger cases per state that the intake tool cannot show (the external steps), and
    /// `promoted`, which it does not show on purpose. For information: nothing to compare with.
    pub ledger_only: Vec<(State, u64)>,
    /// The intake tool is missing a status or sub-status Nancy needs, so a row cannot be compared.
    pub configuration_problems: Vec<String>,
    /// Ledger entries (up to `as_of`) the state machine would have refused.
    pub violations: Vec<Violation>,
    /// Lifecycle entries stamped after `as_of`, left out of the comparison.
    pub entries_after_as_of: u64,
}

impl DriftReport {
    /// `true` if anything needs a person's attention: a count that differs, a configuration
    /// problem, or an illegal entry in the ledger.
    pub fn has_drift(&self) -> bool {
        !self.configuration_problems.is_empty()
            || !self.violations.is_empty()
            || self.rows.iter().any(|row| !row.agrees())
    }

    /// The report as text, for a person to read. Contains counts and the names of states, and
    /// the `seq` of any illegal entry; no report content exists to print.
    pub fn render(&self) -> String {
        let mut out = String::new();
        let _ = writeln!(out, "Drift report: ledger against the intake status export");
        let _ = writeln!(out, "as of {}", self.as_of);
        if self.entries_after_as_of > 0 {
            let _ = writeln!(
                out,
                "{} lifecycle entries are stamped after that time and were left out",
                self.entries_after_as_of
            );
        }
        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "{:<20} {:>7} {:>7}  result",
            "status", "ledger", "intake"
        );
        for row in &self.rows {
            let (shown, result) = match row.intake {
                None => (
                    "-".to_string(),
                    "NOT CONFIGURED in the intake tool".to_string(),
                ),
                Some(intake) if intake == row.ledger => (intake.to_string(), "ok".to_string()),
                Some(intake) if intake < row.ledger => (
                    intake.to_string(),
                    format!("DRIFT: the ledger has {} more", row.ledger - intake),
                ),
                Some(intake) => (
                    intake.to_string(),
                    format!("DRIFT: the intake tool shows {} more", intake - row.ledger),
                ),
            };
            let _ = writeln!(
                out,
                "{:<20} {:>7} {:>7}  {}",
                row.status.name(),
                row.ledger,
                shown,
                result
            );
        }

        let _ = writeln!(out);
        let _ = writeln!(
            out,
            "Ledger only (the intake tool has no status for these, so there is nothing to compare):"
        );
        for (state, count) in &self.ledger_only {
            let _ = writeln!(out, "  {:<22} {count}", state.name());
        }

        if !self.configuration_problems.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "Configuration problems:");
            for problem in &self.configuration_problems {
                let _ = writeln!(out, "  - {problem}");
            }
        }
        if !self.violations.is_empty() {
            let _ = writeln!(out);
            let _ = writeln!(out, "Ledger entries that break the lifecycle:");
            for violation in &self.violations {
                let _ = writeln!(out, "  - seq {}: {}", violation.seq, violation.error);
            }
        }

        let _ = writeln!(out);
        if self.has_drift() {
            let _ = writeln!(
                out,
                "Result: DRIFT. A person should look at the intake tool and the ledger."
            );
        } else {
            let _ = writeln!(out, "Result: no drift in the counts.");
        }
        let _ = writeln!(
            out,
            "Counts only: equal numbers do not show that each report is in the right status \
             (two opposite mistakes cancel out), and the ledger's times are the host clock's."
        );
        out
    }
}

/// Compare the cases in `entries` (a ledger that already verified) with `export`.
pub fn drift_report(entries: &[Entry], export: &Export) -> DriftReport {
    let replayed = replay_until(entries, Some(export.as_of));

    let entries_after_as_of = entries
        .iter()
        .filter(|entry| entry.ts > export.as_of && State::from_event(entry.event_type).is_some())
        .count() as u64;

    let mut ledger_counts = [0u64; IntakeStatus::ALL.len()];
    for case in &replayed.cases {
        let slot = IntakeStatus::ALL
            .iter()
            .position(|status| *status == case.state.intake_status())
            .unwrap_or(0);
        ledger_counts[slot] += 1;
    }

    let mut configuration_problems = Vec::new();
    let mut rows = Vec::new();
    for (index, status) in IntakeStatus::ALL.iter().copied().enumerate() {
        let intake = intake_count(export, status, &mut configuration_problems);
        rows.push(Row {
            status,
            ledger: ledger_counts[index],
            intake,
        });
    }

    let ledger_only = [
        State::Promoted,
        State::ResponseReceived,
        State::OrderIssued,
        State::AttestationReceived,
        State::ChallengeRun,
    ]
    .into_iter()
    .map(|state| {
        let count = replayed
            .cases
            .iter()
            .filter(|case| case.state == state)
            .count() as u64;
        (state, count)
    })
    .collect();

    DriftReport {
        as_of: export.as_of,
        rows,
        ledger_only,
        configuration_problems,
        violations: replayed.violations,
        entries_after_as_of,
    }
}

/// How many reports the intake tool shows for one Nancy status, or `None` (with a problem noted)
/// if the status is not configured. Statuses are found by their English label; the closed status
/// by its built-in id, and counted only through Nancy's own closure sub-statuses.
fn intake_count(export: &Export, status: IntakeStatus, problems: &mut Vec<String>) -> Option<u64> {
    if status != IntakeStatus::Closed {
        return match status_by_label_en(&export.statuses, status.label_en()) {
            Some(found) => Some(export.reports_in_status(&found.id)),
            None => {
                problems.push(format!(
                    "the intake tool has no status labelled \"{}\" (needed for `{}`)",
                    status.label_en(),
                    status.name()
                ));
                None
            }
        };
    }

    let Some(closed) = status_by_id(&export.statuses, BUILT_IN_CLOSED_ID) else {
        problems.push(format!(
            "the export has no status with the id `{BUILT_IN_CLOSED_ID}` (the built-in closed status)"
        ));
        return None;
    };
    let mut total = 0;
    for (label_en, _) in CLOSURE_LABELS {
        match substatus_by_label_en(closed, label_en) {
            Some(sub) => total += export.reports_in_substatus(&closed.id, &sub.id),
            None => problems.push(format!(
                "the closed status has no sub-status labelled \"{label_en}\" (Nancy's closures cannot be counted without it)"
            )),
        }
    }
    Some(total)
}

/// The ledger entries that are lifecycle steps, for callers that want to say how many there are.
pub fn lifecycle_entries(entries: &[Entry]) -> usize {
    entries
        .iter()
        .filter(|entry| {
            !matches!(
                entry.event_type,
                EventType::LedgerInitialised
                    | EventType::RecordShredded
                    | EventType::ExportApproved
            )
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ledger::{ActorRole, CaseId, Hex32};
    use crate::lifecycle::intake::{parse_export, Count, Status, SubStatus};
    use std::collections::BTreeMap;

    fn ts(offset: i64) -> Timestamp {
        Timestamp::from_unix(1_767_225_600 + offset).unwrap()
    }

    fn chain(steps: &[(CaseId, EventType)]) -> Vec<Entry> {
        let genesis = Entry::genesis(ts(0), CaseId::random().unwrap()).unwrap();
        let mut prev = genesis.entry_hash;
        let mut entries = vec![genesis];
        for (index, (case, event)) in steps.iter().enumerate() {
            let entry = Entry::new(
                index as u64 + 1,
                ts(index as i64 + 1),
                *case,
                *event,
                ActorRole::Custodian,
                Hex32::ZERO,
                prev,
            )
            .unwrap();
            prev = entry.entry_hash;
            entries.push(entry);
        }
        entries
    }

    fn label(en: &str) -> BTreeMap<String, String> {
        BTreeMap::from([("en".to_string(), en.to_string())])
    }

    /// An export that configures everything Nancy needs, with the given counts by status name.
    fn export(as_of: Timestamp, counts: &[(&str, u64)]) -> Export {
        let mut statuses: Vec<Status> = IntakeStatus::ALL
            .iter()
            .filter(|status| **status != IntakeStatus::Closed)
            .map(|status| Status {
                id: format!("id-{}", status.name()),
                label: label(status.label_en()),
                order: 1,
                tip_timetolive: None,
                substatuses: vec![],
            })
            .collect();
        statuses.push(Status {
            id: "closed".into(),
            label: label("Closed"),
            order: 9,
            tip_timetolive: None,
            substatuses: CLOSURE_LABELS
                .iter()
                .enumerate()
                .map(|(i, (en, _))| SubStatus {
                    id: format!("sub-{i}"),
                    label: label(en),
                    order: i as i64,
                    tip_timetolive: 0,
                })
                .collect(),
        });
        let counts = counts
            .iter()
            .map(|(name, reports)| match *name {
                "closed" => Count {
                    status: "closed".into(),
                    substatus: Some("sub-0".into()),
                    reports: *reports,
                },
                other => Count {
                    status: format!("id-{other}"),
                    substatus: None,
                    reports: *reports,
                },
            })
            .collect();
        Export {
            as_of,
            statuses,
            counts,
        }
    }

    /// Four cases: reported, promoted, in the middle of a challenge, closed.
    fn four_cases() -> Vec<Entry> {
        let ids: Vec<CaseId> = (0..4).map(|_| CaseId::random().unwrap()).collect();
        let mut steps = Vec::new();
        for id in &ids {
            steps.push((*id, EventType::Reported));
        }
        for id in &ids[1..] {
            steps.push((*id, EventType::Triaged));
        }
        steps.push((ids[1], EventType::Promoted));
        for id in &ids[2..] {
            steps.push((*id, EventType::LegalRouteChosen));
            steps.push((*id, EventType::RequestSent));
        }
        steps.push((ids[2], EventType::AttestationReceived));
        steps.push((ids[2], EventType::ChallengeRun));
        steps.push((ids[3], EventType::Closed));
        chain(&steps)
    }

    fn by_status(report: &DriftReport, status: IntakeStatus) -> &Row {
        report.rows.iter().find(|row| row.status == status).unwrap()
    }

    #[test]
    fn matching_counts_show_no_drift() {
        let entries = four_cases();
        // reported: case 0. triaged: case 1 (promoted, hidden). request_sent: case 2 (in a
        // challenge, which the intake tool cannot show). closed: case 3.
        let report = drift_report(
            &entries,
            &export(
                ts(1000),
                &[
                    ("reported", 1),
                    ("triaged", 1),
                    ("legal_route_chosen", 0),
                    ("request_sent", 1),
                    ("closed", 1),
                ],
            ),
        );
        assert!(!report.has_drift(), "{}", report.render());
        assert_eq!(by_status(&report, IntakeStatus::Triaged).ledger, 1);
        assert_eq!(by_status(&report, IntakeStatus::RequestSent).ledger, 1);
        assert!(report.ledger_only.contains(&(State::Promoted, 1)));
        assert!(report.ledger_only.contains(&(State::ChallengeRun, 1)));
        assert!(report.render().contains("Result: no drift"));
    }

    #[test]
    fn a_status_changed_on_one_side_only_is_drift() {
        let entries = four_cases();
        // Someone moved a report to `triaged` in the intake tool without recording it.
        let report = drift_report(
            &entries,
            &export(
                ts(1000),
                &[
                    ("reported", 0),
                    ("triaged", 2),
                    ("request_sent", 1),
                    ("closed", 1),
                ],
            ),
        );
        assert!(report.has_drift());
        assert!(!by_status(&report, IntakeStatus::Reported).agrees());
        assert!(!by_status(&report, IntakeStatus::Triaged).agrees());
        assert!(by_status(&report, IntakeStatus::RequestSent).agrees());
        let text = report.render();
        assert!(text.contains("DRIFT: the ledger has 1 more"), "{text}");
        assert!(
            text.contains("DRIFT: the intake tool shows 1 more"),
            "{text}"
        );
        assert!(text.contains("Result: DRIFT"));
    }

    #[test]
    fn a_step_the_intake_tool_cannot_see_is_not_drift() {
        // Case 2 is at `challenge_run`; the intake tool still shows `request_sent`. That is the
        // rule, not a mismatch.
        let report = drift_report(
            &four_cases(),
            &export(
                ts(1000),
                &[
                    ("reported", 1),
                    ("triaged", 1),
                    ("request_sent", 1),
                    ("closed", 1),
                ],
            ),
        );
        assert!(by_status(&report, IntakeStatus::RequestSent).agrees());
    }

    #[test]
    fn only_closures_made_by_nancy_are_counted() {
        let entries = four_cases();
        // Two reports were closed in the intake tool for other reasons: they carry no Nancy
        // sub-status, so they are not Nancy's closures.
        let mut export = export(
            ts(1000),
            &[
                ("reported", 1),
                ("triaged", 1),
                ("request_sent", 1),
                ("closed", 1),
            ],
        );
        export.counts.push(Count {
            status: "closed".into(),
            substatus: None,
            reports: 2,
        });
        assert!(!drift_report(&entries, &export).has_drift());
    }

    #[test]
    fn entries_after_the_export_time_are_left_out() {
        let case = CaseId::random().unwrap();
        let entries = chain(&[
            (case, EventType::Reported), // +1
            (case, EventType::Triaged),  // +2
            (case, EventType::Closed),   // +3, after the export
        ]);
        let report = drift_report(
            &entries,
            &export(
                ts(2),
                &[
                    ("reported", 0),
                    ("triaged", 1),
                    ("legal_route_chosen", 0),
                    ("request_sent", 0),
                    ("closed", 0),
                ],
            ),
        );
        assert!(!report.has_drift(), "{}", report.render());
        assert_eq!(report.entries_after_as_of, 1);
        assert!(report
            .render()
            .contains("1 lifecycle entries are stamped after"));
    }

    #[test]
    fn a_missing_status_or_sub_status_is_a_configuration_problem() {
        let entries = four_cases();
        let mut missing_status = export(
            ts(1000),
            &[
                ("reported", 1),
                ("triaged", 1),
                ("request_sent", 1),
                ("closed", 1),
            ],
        );
        missing_status
            .statuses
            .retain(|status| status.label.get("en").map(String::as_str) != Some("Triaged"));
        missing_status
            .counts
            .retain(|count| count.status != "id-triaged");
        let report = drift_report(&entries, &missing_status);
        assert!(report.has_drift());
        assert_eq!(by_status(&report, IntakeStatus::Triaged).intake, None);
        assert!(report.configuration_problems[0].contains("\"Triaged\""));
        assert!(report.render().contains("NOT CONFIGURED"));

        let mut no_closed = export(ts(1000), &[("reported", 1)]);
        no_closed.statuses.retain(|status| status.id != "closed");
        let report = drift_report(&entries, &no_closed);
        assert!(report
            .configuration_problems
            .iter()
            .any(|p| p.contains("`closed`")));

        let mut missing_sub = export(
            ts(1000),
            &[
                ("reported", 1),
                ("triaged", 1),
                ("request_sent", 1),
                ("closed", 1),
            ],
        );
        for status in &mut missing_sub.statuses {
            status.substatuses.retain(|sub| sub.id != "sub-3");
        }
        let report = drift_report(&entries, &missing_sub);
        assert!(report.has_drift());
        assert!(report
            .configuration_problems
            .iter()
            .any(|p| p.contains("Nancy: could not proceed")));
    }

    #[test]
    fn an_illegal_entry_in_the_ledger_is_drift_even_when_the_counts_agree() {
        let case = CaseId::random().unwrap();
        let entries = chain(&[(case, EventType::Reported), (case, EventType::OrderIssued)]);
        let report = drift_report(
            &entries,
            &export(
                ts(1000),
                &[
                    ("reported", 1),
                    ("triaged", 0),
                    ("legal_route_chosen", 0),
                    ("request_sent", 0),
                    ("closed", 0),
                ],
            ),
        );
        assert!(report.rows.iter().all(Row::agrees));
        assert_eq!(report.violations.len(), 1);
        assert!(report.has_drift());
        assert!(report.render().contains("seq 2:"));
    }

    #[test]
    fn an_empty_ledger_and_an_empty_export_agree() {
        let entries = chain(&[]);
        let report = drift_report(&entries, &export(ts(10), &[]));
        assert!(!report.has_drift(), "{}", report.render());
        assert_eq!(lifecycle_entries(&entries), 0);
    }

    #[test]
    fn the_report_text_carries_the_limit() {
        let text = drift_report(&chain(&[]), &export(ts(10), &[])).render();
        assert!(text.contains("Counts only"), "{text}");
        assert!(text.contains("cancel out"), "{text}");
    }

    #[test]
    fn a_parsed_export_works_end_to_end() {
        let text = r#"{
          "format": "nancy-globaleaks-status-export", "format_version": 1,
          "as_of": "2026-01-01T00:00:30Z",
          "statuses": [
            {"id": "a", "label": {"en": "Reported"}, "order": 1},
            {"id": "b", "label": {"en": "Triaged"}, "order": 2},
            {"id": "c", "label": {"en": "Legal route chosen"}, "order": 3},
            {"id": "d", "label": {"en": "Request sent"}, "order": 4},
            {"id": "closed", "label": {"en": "Closed"}, "order": 5, "substatuses": [
              {"id": "s1", "label": {"en": "Nancy: tracking complete"}, "order": 1, "tip_timetolive": 0},
              {"id": "s2", "label": {"en": "Nancy: withdrawn by the reporter"}, "order": 2, "tip_timetolive": 0},
              {"id": "s3", "label": {"en": "Nancy: out of scope"}, "order": 3, "tip_timetolive": 0},
              {"id": "s4", "label": {"en": "Nancy: could not proceed"}, "order": 4, "tip_timetolive": 0}
            ]}
          ],
          "counts": [{"status": "a", "reports": 1}]
        }"#;
        let export = parse_export(text).unwrap();
        let case = CaseId::random().unwrap();
        let report = drift_report(&chain(&[(case, EventType::Reported)]), &export);
        assert!(!report.has_drift(), "{}", report.render());
    }
}
