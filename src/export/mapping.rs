// SPDX-License-Identifier: AGPL-3.0-or-later
//! `export/oecd/mapping.yaml`: one line per criterion saying where its value comes from.

use std::collections::BTreeSet;

use serde::Deserialize;

use crate::taxonomy::crosswalk::TargetList;

/// Where the value of a criterion comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fill {
    SheetTitle,
    SheetDescription,
    SheetAiRelation,
    Submitter,
    SheetDate,
    SheetCountries,
    CaseSources,
    SheetSystemName,
    SheetOrganisations,
    SheetSeverity,
    SheetHarmTypes,
    CrosswalkAffectedGroup,
    CaseRightAffected,
    SheetActions,
    NancyExtensions,
    /// Free text a person may add under `other_criteria`. The only fill used more than once.
    SheetOptional,
}

impl Fill {
    /// Every fill except [`Fill::SheetOptional`]; each belongs to exactly one criterion.
    pub const ONCE: [Fill; 15] = [
        Fill::SheetTitle,
        Fill::SheetDescription,
        Fill::SheetAiRelation,
        Fill::Submitter,
        Fill::SheetDate,
        Fill::SheetCountries,
        Fill::CaseSources,
        Fill::SheetSystemName,
        Fill::SheetOrganisations,
        Fill::SheetSeverity,
        Fill::SheetHarmTypes,
        Fill::CrosswalkAffectedGroup,
        Fill::CaseRightAffected,
        Fill::SheetActions,
        Fill::NancyExtensions,
    ];
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    pub element: String,
    pub fill: Fill,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub target: String,
    pub rows: Vec<Row>,
}

impl Mapping {
    /// Every problem with the mapping against the field list. Empty means usable.
    pub fn check(&self, list: &TargetList) -> Vec<String> {
        let mut problems = Vec::new();
        if list.id.as_deref() != Some(self.target.as_str()) {
            problems.push(format!(
                "mapping: target `{}` is not the field list's id",
                self.target
            ));
        }
        let mut seen = BTreeSet::new();
        for row in &self.rows {
            let element = list
                .elements
                .iter()
                .find(|e| e.id.as_deref() == Some(row.element.as_str()));
            match element {
                None => problems.push(format!(
                    "mapping: `{}` is not in the field list",
                    row.element
                )),
                Some(element) if element.mandatory && row.fill == Fill::SheetOptional => {
                    problems.push(format!(
                        "mapping: `{}` is mandatory and cannot be filled as optional",
                        row.element
                    ));
                }
                Some(_) => {}
            }
            if !seen.insert(row.element.as_str()) {
                problems.push(format!("mapping: `{}` is listed twice", row.element));
            }
        }
        for id in list.elements.iter().filter_map(|e| e.id.as_deref()) {
            if !seen.contains(id) {
                problems.push(format!("mapping: `{id}` has no row"));
            }
        }
        for fill in Fill::ONCE {
            let uses = self.rows.iter().filter(|row| row.fill == fill).count();
            if uses != 1 {
                problems.push(format!(
                    "mapping: fill {fill:?} must be used once, not {uses} times"
                ));
            }
        }
        problems
    }

    /// The criterion filled by `fill`.
    pub fn element_for(&self, fill: Fill) -> Option<&str> {
        self.rows
            .iter()
            .find(|row| row.fill == fill)
            .map(|row| row.element.as_str())
    }
}
