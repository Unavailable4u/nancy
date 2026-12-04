// SPDX-License-Identifier: AGPL-3.0-or-later
//! Aggregate counts with suppression, the differencing check and the report (Patch 18, ADR-0014).
//!
//! ```text
//!   ledger + stores + KEK ──► Gate::records ──► valid, unshredded promoted records
//!        │
//!        ▼
//!   nancy aggregate build ──► release.json   counts per taxonomy term, small cells hidden
//!        │                    (--previous old.json: refused if the pair would reveal a cell)
//!        ▼
//!   nancy aggregate check old.json new.json ──► the differencing check on two releases
//!   nancy aggregate report ──► report.en.md / report.es.md   (DRAFT until k is set)
//! ```
//!
//! What the design rules out, and why:
//!
//! * **No published cell below k** (red line 5). A cell is a taxonomy term on one axis and the
//!   number of records that carry it. A count below k, zero included, is not published. The
//!   record total is not published when it is below k either.
//! * **No subtraction.** Hiding one cell is not enough when a reader can add up the others. The
//!   suppression in [`suppress`] hides more cells until the hidden ones cannot be narrowed below
//!   the full range 0 to k−1, even for a reader who knows the exact sum of the axis, which Nancy
//!   never publishes. A search over every table with up to six cells and sixteen records found no
//!   violation; see ADR-0014 for what that does and does not show.
//! * **No percentages, no cross-tabulation.** A percentage of a tiny count is a count in
//!   disguise, and a cross-tabulation of two axes is exactly the rare combination the promotion
//!   gate exists to flag. A release holds one axis at a time and the total.
//! * **No second release that undoes the first.** [`diff::check`] compares two releases using
//!   only what is published in them, and refuses a pair that would show how few records changed.
//! * **Same input, same bytes.** There is no clock, random value or hash-map order in the output.
//! * **A release is a DRAFT until Kamanau sets k.** The k in the code is a placeholder
//!   ([`DEFAULT_K`]). `publishable` stays `false` until a person records a decision; the command
//!   line can raise k but never lower it below the default.
//!
//! Only reporter-derived records are suppressed. The public cases and the terms data are public
//! records and are listed in the report as they are.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::taxonomy::build::CompiledTaxonomy;

pub mod commands;
pub mod diff;
pub mod report;
pub mod suppress;

/// The release format. Raise it when the JSON changes shape.
pub const FORMAT: u32 = 1;

/// The k used when none is given: a conservative placeholder, **not** a decision. Kamanau sets
/// the real value (open question 35); a release made with this value is a draft.
pub const DEFAULT_K: u64 = 10;

/// The smallest k the library accepts. Below 2 a "suppressed" cell would hide nothing.
pub const MIN_K: u64 = 2;

/// The counts per axis before suppression. This is the sensitive form: it never leaves memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Counts {
    /// Records counted.
    pub records: u64,
    pub axes: Vec<AxisCounts>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxisCounts {
    pub axis: String,
    /// Every term of the axis in file order, with how many records carry it.
    pub terms: Vec<(String, u64)>,
}

/// Count how many records carry each term. A record is a sealed `record` object from the
/// promotion gate; a term a record does not hold counts zero, and a value that is not a term of
/// the axis is ignored.
pub fn count(taxonomy: &CompiledTaxonomy, records: &[Value]) -> Counts {
    let mut axes = Vec::with_capacity(taxonomy.axes.len());
    for axis in &taxonomy.axes {
        let mut tally: BTreeMap<&str, u64> = axis
            .terms
            .iter()
            .map(|term| (term.id.as_str(), 0))
            .collect();
        for record in records {
            let Some(values) = record.get(&axis.id).and_then(Value::as_array) else {
                continue;
            };
            // A record lists each term once (the schema says so); count a repeat once anyway.
            let mut seen: Vec<&str> = values.iter().filter_map(Value::as_str).collect();
            seen.sort_unstable();
            seen.dedup();
            for id in seen {
                if let Some(slot) = tally.get_mut(id) {
                    *slot += 1;
                }
            }
        }
        axes.push(AxisCounts {
            axis: axis.id.clone(),
            terms: axis
                .terms
                .iter()
                .map(|term| (term.id.clone(), tally[term.id.as_str()]))
                .collect(),
        });
    }
    Counts {
        records: records.len() as u64,
        axes,
    }
}

/// One published cell. `count` is `None` when the cell is suppressed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub term: String,
    pub count: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AxisRelease {
    pub axis: String,
    /// True when the cells of this axis add up to the record total, so a reader can subtract.
    /// Only the record total and this flag are published, never the sum of the cells.
    pub sums_to_records: bool,
    pub cells: Vec<Cell>,
}

/// What may be published: counts with the small cells hidden. Holds no percentage.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Release {
    pub format: u32,
    pub taxonomy_version: String,
    /// The threshold: no published cell is below it.
    pub k: u64,
    /// The number of records, or `None` when it is below k or when showing it would let a
    /// reader narrow the cells of an axis that is entirely hidden.
    pub records: Option<u64>,
    /// False until a person has set k and recorded the decision (red line 5). Always false for
    /// now: nothing in the code sets it.
    pub publishable: bool,
    pub axes: Vec<AxisRelease>,
}

/// Apply the suppression to counts. `k` is raised to [`MIN_K`] if lower. The result is a pure
/// function of its arguments.
pub fn release(counts: &Counts, taxonomy_version: &str, k: u64) -> Release {
    let k = k.max(MIN_K);
    let mut total = (counts.records >= k).then_some(counts.records);
    let axes: Vec<AxisRelease> = counts
        .axes
        .iter()
        .map(|axis| {
            let values: Vec<u64> = axis.terms.iter().map(|(_, n)| *n).collect();
            // A cell holding nearly every record points at the few that lack the term.
            let forced: Vec<usize> = match total {
                Some(n) => values
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| **v >= k && n - **v < k)
                    .map(|(i, _)| i)
                    .collect(),
                None => Vec::new(),
            };
            let shown = suppress::suppress(&values, k, &forced);
            AxisRelease {
                axis: axis.axis.clone(),
                sums_to_records: values.iter().sum::<u64>() == counts.records,
                cells: axis
                    .terms
                    .iter()
                    .zip(shown)
                    .map(|((term, _), count)| Cell {
                        term: term.clone(),
                        count,
                    })
                    .collect(),
            }
        })
        .collect();
    // An axis with every cell hidden cannot be protected any further by hiding cells. A reader
    // who knows the axis adds up to the record total can still narrow what is hidden if the
    // total is shown, so the total is withheld when that can happen.
    let exposed = |axis: &AxisCounts| {
        let values: Vec<u64> = axis.terms.iter().map(|(_, n)| *n).collect();
        let all_hidden = vec![true; values.len()];
        !suppress::audit_ok(&values, &all_hidden, k)
            && axes
                .iter()
                .find(|released| released.axis == axis.axis)
                .is_some_and(|released| released.cells.iter().all(|cell| cell.count.is_none()))
    };
    if counts.axes.iter().any(exposed) {
        total = None;
    }
    Release {
        format: FORMAT,
        taxonomy_version: taxonomy_version.to_string(),
        k,
        records: total,
        publishable: false,
        axes,
    }
}

impl Release {
    /// The release as JSON text with a trailing newline. Field order is fixed, so the same
    /// release always gives the same bytes.
    pub fn to_json(&self) -> String {
        let mut text = serde_json::to_string_pretty(self)
            .expect("a release holds only strings, numbers and booleans");
        text.push('\n');
        text
    }

    pub fn from_json(text: &str) -> Result<Release, String> {
        let release: Release = serde_json::from_str(text).map_err(|err| {
            // Keep the message to one line, without quoting the input.
            format!("not a release file: {}", err.classify_name())
        })?;
        if release.format != FORMAT {
            return Err(format!(
                "release format {} is not supported (expected {FORMAT})",
                release.format
            ));
        }
        Ok(release)
    }

    /// Cells published and cells hidden, over all axes.
    pub fn cell_counts(&self) -> (usize, usize) {
        let shown = self
            .axes
            .iter()
            .flat_map(|axis| &axis.cells)
            .filter(|cell| cell.count.is_some())
            .count();
        let total: usize = self.axes.iter().map(|axis| axis.cells.len()).sum();
        (shown, total - shown)
    }

    /// Every published count is at least `k`, and so is the total. The property the acceptance
    /// box asks for.
    pub fn no_cell_below_k(&self) -> bool {
        self.records.is_none_or(|n| n >= self.k)
            && self
                .axes
                .iter()
                .flat_map(|axis| &axis.cells)
                .all(|cell| cell.count.is_none_or(|n| n >= self.k))
    }
}

trait ClassifyName {
    fn classify_name(&self) -> &'static str;
}

impl ClassifyName for serde_json::Error {
    fn classify_name(&self) -> &'static str {
        match self.classify() {
            serde_json::error::Category::Io => "cannot be read",
            serde_json::error::Category::Syntax => "not valid JSON",
            serde_json::error::Category::Data => "the fields do not match a release",
            serde_json::error::Category::Eof => "the file ends too early",
        }
    }
}
