// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Chile regime map (Patch 17, ADR-0013): a dated, sourced map of which Chilean rules cover
//! which kinds of incident, where the answer is unclear, and when the rules change.
//!
//! ```text
//!   regime/instruments.yaml  regime/timeline.yaml  regime/coverage.yaml      (CC-BY-4.0 data)
//!        │  every row: an as-of date, sources, and a review state
//!        ▼
//!   nancy regime validate ──► checks ids against the taxonomy, sources, dates, wording
//!        │
//!        ▼
//!   nancy regime build ──► regime.json + index.en.html + index.es.html   reviewed rows only
//!   nancy regime build --include-unreviewed ──► *.draft.* files, marked NOT FOR PUBLICATION
//! ```
//!
//! What the design rules out, and why:
//!
//! * **Nothing is published until Kamanau's lawyers have reviewed it** (red line 8). A row is
//!   `unreviewed` until a person with the role `lawyer` records a review date. `build` leaves
//!   unreviewed rows out, and a reviewed row may not rely on an unreviewed one.
//! * **Nancy does not decide what the law says.** The data holds what a primary source says, a
//!   subject match, and questions. [`validate::conclusive_wording`] refuses a list of words that
//!   state a legal conclusion. It is a net with holes; the lawyer's review is the real check.
//! * **Every row carries an as-of date and sources**, and a published row needs a primary source
//!   whose text the drafter actually saw (`retrieved`).
//! * **A bill's status is checked on the Chamber's site** by a person before its row can be
//!   reviewed (`status_verified_on`, `status_verified_url`).
//! * **No network.** Nancy reads the three files and writes three files. It checks no address.
//!   `retrieved` records what a person saw; Nancy cannot tell whether a source has changed.
//!
//! Modules: [`validate`] (the rules), [`build`] (JSON and pages), [`commands`] (the
//! `nancy regime` commands). Dates, URLs and bilingual text reuse the checks of [`crate::claims`].

use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::claims::Bi;
use crate::taxonomy::loader::short_message;
use crate::taxonomy::model::EsReview;
use crate::taxonomy::Issue;

pub mod build;
pub mod commands;
pub mod validate;

/// Where the shipped map lives, relative to the repository root.
pub const DEFAULT_PATH: &str = "regime";
pub const INSTRUMENTS_FILE: &str = "instruments.yaml";
pub const TIMELINE_FILE: &str = "timeline.yaml";
pub const COVERAGE_FILE: &str = "coverage.yaml";

/// How close a source is to the law itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// The law, the gazette, the decision, the legislature's own record.
    Primary,
    /// An authority's own news item or report.
    OfficialSummary,
    /// Anyone else.
    Secondary,
}

impl SourceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            SourceKind::Primary => "primary",
            SourceKind::OfficialSummary => "official_summary",
            SourceKind::Secondary => "secondary",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub url: String,
    pub kind: SourceKind,
    pub note: Option<String>,
    /// The date a person saw text from this address. `null` means it was not seen.
    pub retrieved: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    Unreviewed,
    Reviewed,
}

impl ReviewState {
    pub fn as_str(self) -> &'static str {
        match self {
            ReviewState::Unreviewed => "unreviewed",
            ReviewState::Reviewed => "reviewed",
        }
    }
}

/// Whether Kamanau's lawyers have reviewed a row. The reviewer is a role, never a name.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Review {
    pub state: ReviewState,
    /// Must be `lawyer` for a reviewed row.
    pub by: Option<String>,
    /// The review date.
    pub date: Option<String>,
}

impl Review {
    pub fn is_reviewed(&self) -> bool {
        self.state == ReviewState::Reviewed
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstrumentKind {
    ConstitutionalReform,
    Statute,
    AmendingStatute,
    Regulation,
    Bill,
    CourtDecision,
}

impl InstrumentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            InstrumentKind::ConstitutionalReform => "constitutional_reform",
            InstrumentKind::Statute => "statute",
            InstrumentKind::AmendingStatute => "amending_statute",
            InstrumentKind::Regulation => "regulation",
            InstrumentKind::Bill => "bill",
            InstrumentKind::CourtDecision => "court_decision",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InstrumentStatus {
    InForce,
    NotYetInForce,
    /// A bill that is still moving through Congress.
    InProgress,
    Decided,
}

impl InstrumentStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            InstrumentStatus::InForce => "in_force",
            InstrumentStatus::NotYetInForce => "not_yet_in_force",
            InstrumentStatus::InProgress => "in_progress",
            InstrumentStatus::Decided => "decided",
        }
    }
}

/// A date on which the status or the text of an instrument changes, as a law schedules it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScheduledChange {
    pub date: String,
    pub what: Bi,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Instrument {
    pub id: String,
    /// The id of the matching term on the taxonomy's `regime` axis, if there is one.
    pub regime_term: Option<String>,
    pub kind: InstrumentKind,
    pub citation: String,
    pub title: Bi,
    pub status: InstrumentStatus,
    pub status_note: Option<Bi>,
    pub scheduled_change: Option<ScheduledChange>,
    /// Record ids in the Externado instruments database, from the taxonomy's local list
    /// (`crosswalk/targets/externado.yaml`). The map links to the database and copies nothing.
    #[serde(default)]
    pub externado: Vec<String>,
    /// Bills only: when a person read the status on the Chamber's site, and at which address.
    pub status_verified_on: Option<String>,
    pub status_verified_url: Option<String>,
    pub as_of: String,
    pub sources: Vec<Source>,
    pub review: Review,
    /// Notes for the maintainers. Never published.
    #[serde(default)]
    pub open_items: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EventKind {
    Enacted,
    Decision,
    Bill,
    Agency,
    /// A date a law fixes for the future.
    Scheduled,
}

impl EventKind {
    pub fn as_str(self) -> &'static str {
        match self {
            EventKind::Enacted => "enacted",
            EventKind::Decision => "decision",
            EventKind::Bill => "bill",
            EventKind::Agency => "agency",
            EventKind::Scheduled => "scheduled",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub id: String,
    pub date: String,
    pub kind: EventKind,
    pub instruments: Vec<String>,
    pub text: Bi,
    pub as_of: String,
    pub sources: Vec<Source>,
    pub review: Review,
    #[serde(default)]
    pub open_items: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GapKind {
    Question,
    Analysis,
}

impl GapKind {
    pub fn as_str(self) -> &'static str {
        match self {
            GapKind::Question => "question",
            GapKind::Analysis => "analysis",
        }
    }
}

/// A place where the answer is unclear. Always an analysis for lawyers, never a legal conclusion.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gap {
    pub id: String,
    pub kind: GapKind,
    pub text: Bi,
}

/// An instrument that plausibly bears on a kind of incident, on subject alone.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Link {
    pub instrument: String,
    pub why: Bi,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub id: String,
    pub title: Bi,
    /// Taxonomy `harm_type` ids. Empty for a cross-cutting row.
    #[serde(default)]
    pub harm_types: Vec<String>,
    #[serde(default)]
    pub data_layers: Vec<String>,
    #[serde(default)]
    pub contexts: Vec<String>,
    pub plausibly_covered_by: Vec<Link>,
    #[serde(default)]
    pub gaps: Vec<Gap>,
    pub as_of: String,
    pub sources: Vec<Source>,
    pub review: Review,
    #[serde(default)]
    pub open_items: Vec<String>,
}

/// What the three files share, so the rules that apply to every row are written once.
pub trait Meta {
    /// `instrument`, `event` or `row`: the first part of a row's location in a message.
    fn what(&self) -> &'static str;
    fn id(&self) -> &str;
    fn as_of(&self) -> &str;
    fn sources(&self) -> &[Source];
    fn review(&self) -> &Review;
    fn open_items(&self) -> &[String];
}

macro_rules! impl_meta {
    ($ty:ty, $what:expr) => {
        impl Meta for $ty {
            fn what(&self) -> &'static str {
                $what
            }
            fn id(&self) -> &str {
                &self.id
            }
            fn as_of(&self) -> &str {
                &self.as_of
            }
            fn sources(&self) -> &[Source] {
                &self.sources
            }
            fn review(&self) -> &Review {
                &self.review
            }
            fn open_items(&self) -> &[String] {
                &self.open_items
            }
        }
    };
}

impl_meta!(Instrument, "instrument");
impl_meta!(Event, "event");
impl_meta!(Row, "row");

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct InstrumentsFile {
    es_review: EsReview,
    instruments: Vec<Instrument>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct TimelineFile {
    es_review: EsReview,
    events: Vec<Event>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CoverageFile {
    es_review: EsReview,
    rows: Vec<Row>,
}

/// The three files, read.
#[derive(Debug, Clone)]
pub struct RegimeMap {
    pub instruments: Vec<Instrument>,
    pub events: Vec<Event>,
    pub rows: Vec<Row>,
    /// The files whose Spanish text no native legal reader has signed off.
    pub es_pending: Vec<&'static str>,
}

fn read<T: for<'de> Deserialize<'de>>(
    dir: &Path,
    file: &str,
    issues: &mut Vec<Issue>,
) -> Option<T> {
    let text = match fs::read_to_string(dir.join(file)) {
        Ok(text) => text,
        Err(err) => {
            issues.push(Issue::new(file, format!("cannot read file: {err}")));
            return None;
        }
    };
    match serde_saphyr::from_str::<T>(&text) {
        Ok(value) => Some(value),
        Err(err) => {
            issues.push(Issue::new(file, short_message(&err.to_string())));
            None
        }
    }
}

/// Read the three files. Every file that cannot be read is reported, not only the first.
pub fn load(dir: &Path) -> Result<RegimeMap, Vec<Issue>> {
    let mut issues = Vec::new();
    if !dir.is_dir() {
        return Err(vec![Issue::new(
            dir.display().to_string(),
            "regime directory not found (expected instruments.yaml, timeline.yaml and coverage.yaml)",
        )]);
    }
    let instruments: Option<InstrumentsFile> = read(dir, INSTRUMENTS_FILE, &mut issues);
    let timeline: Option<TimelineFile> = read(dir, TIMELINE_FILE, &mut issues);
    let coverage: Option<CoverageFile> = read(dir, COVERAGE_FILE, &mut issues);
    match (instruments, timeline, coverage) {
        (Some(instruments), Some(timeline), Some(coverage)) => {
            let mut es_pending = Vec::new();
            if instruments.es_review == EsReview::Pending {
                es_pending.push(INSTRUMENTS_FILE);
            }
            if timeline.es_review == EsReview::Pending {
                es_pending.push(TIMELINE_FILE);
            }
            if coverage.es_review == EsReview::Pending {
                es_pending.push(COVERAGE_FILE);
            }
            Ok(RegimeMap {
                instruments: instruments.instruments,
                events: timeline.events,
                rows: coverage.rows,
                es_pending,
            })
        }
        _ => Err(issues),
    }
}
