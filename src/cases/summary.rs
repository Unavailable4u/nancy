// SPDX-License-Identifier: AGPL-3.0-or-later
//! Counts by axis value across the case files.
//!
//! A case counts once for each distinct value it codes on an axis, so an axis with several values
//! per case can add up to more than the number of cases. An axis the record is silent on
//! (`values: []`) counts under `not_stated`.
//!
//! These are counts of records in a hand-picked seed set. They say nothing about how common
//! anything is. `nancy cases summary` prints that warning with the numbers.

use super::loader::LoadedCase;
use super::model::InformationLevel;
use super::validate::TaxonomyIndex;

/// Counts for one axis, in taxonomy term order. Only values used at least once are listed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AxisCounts {
    pub axis: String,
    pub values: Vec<(String, usize)>,
    pub not_stated: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub cases: usize,
    pub limited_information: usize,
    pub sources: usize,
    pub axes: Vec<AxisCounts>,
}

/// Count the coded values of `cases`. Values that are not on the axis (which validation rejects)
/// are ignored here.
pub fn summarize(cases: &[LoadedCase], taxonomy: &TaxonomyIndex) -> Summary {
    let axes = taxonomy
        .axes
        .iter()
        .map(|axis| {
            let mut values: Vec<(String, usize)> =
                axis.terms.iter().map(|t| (t.id.clone(), 0)).collect();
            let mut not_stated = 0;
            for loaded in cases {
                let Some(entry) = loaded.case.coding.get(&axis.id) else {
                    continue;
                };
                let coded = entry.values.as_deref().unwrap_or_default();
                if coded.is_empty() {
                    not_stated += 1;
                    continue;
                }
                let mut seen: Vec<&str> = Vec::new();
                for value in coded {
                    if seen.contains(&value.as_str()) {
                        continue;
                    }
                    seen.push(value);
                    if let Some((_, count)) = values.iter_mut().find(|(id, _)| id == value) {
                        *count += 1;
                    }
                }
            }
            values.retain(|(_, count)| *count > 0);
            AxisCounts {
                axis: axis.id.clone(),
                values,
                not_stated,
            }
        })
        .collect();

    Summary {
        cases: cases.len(),
        limited_information: cases
            .iter()
            .filter(|c| c.case.information_level == Some(InformationLevel::Limited))
            .count(),
        sources: cases.iter().map(|c| c.case.sources.len()).sum(),
        axes,
    }
}
