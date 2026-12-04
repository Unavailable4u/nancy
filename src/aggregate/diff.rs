// SPDX-License-Identifier: AGPL-3.0-or-later
//! The differencing check (Patch 18, step 2): compare two releases and refuse a pair that would
//! show how few records changed between them.
//!
//! Each release is safe alone. Two of them are not always: a cell hidden in the first and shown
//! in the second says the old value was at most the new one, and a total that moved by 2 says
//! two records arrived. The check uses **only what is published in the two releases**, so it
//! can be run by anyone who holds both, including a reviewer.
//!
//! The rules, with `k` the larger of the two thresholds and `Δ` a new value minus an old one:
//!
//! 1. **Total.** If both totals are published, `Δ` is 0 or at least `k` in size.
//! 2. **Cells.** For a cell published in both, `Δ` is 0 or at least `k` in size.
//! 3. **Reveal.** Cells hidden before and published now are bounded from below by what is new
//!    (the old value is at least the new one minus the records that arrived). So the new values
//!    must fit inside the records that could have arrived at them: the total's `Δ`, less what
//!    went to the cells published both times when every record has one term on the axis. Then
//!    the old value could have been anything from 0 to k−1. If the total's `Δ` is 0 or
//!    negative, no cell may be revealed. Records removed in between only make the number that
//!    arrived larger, so the rule stays safe. A new value also caps the old one, so on such an
//!    axis each revealed value must be at least what the old hidden cells held together.
//!    A hidden cell therefore comes back only when the data has grown a good deal.
//! 4. **Hidden mass.** On an axis whose cells add up to the record total in both releases, the
//!    hidden cells' sum is the total minus the published cells. If a cell is hidden in both
//!    releases, that sum's `Δ` is 0 or at least `k` in size.
//! 5. **Withdrawn.** A cell published before is still published. If it were hidden now, a reader
//!    would still hold its old value as a lower bound on the new one and could use it against
//!    the cells that stay hidden.
//! 6. **Same shape.** Both releases use the same taxonomy version. A new version can split or
//!    merge terms, so the pair is refused until a person decides how to publish across it.
//!
//! What this does not do: it compares the releases it is given. A release published earlier and
//! left out is not checked; the person publishing keeps the list (ADR-0014).

use std::collections::BTreeMap;

use super::Release;

/// Which rule a finding comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rule {
    Shape,
    Total,
    Cell,
    Reveal,
    HiddenMass,
    Withdrawn,
}

impl Rule {
    pub fn as_str(self) -> &'static str {
        match self {
            Rule::Shape => "shape",
            Rule::Total => "total",
            Rule::Cell => "cell",
            Rule::Reveal => "reveal",
            Rule::HiddenMass => "hidden-mass",
            Rule::Withdrawn => "withdrawn",
        }
    }
}

/// One reason to refuse the pair. The text names a term and a rule, never a hidden count.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finding {
    pub rule: Rule,
    pub message: String,
}

/// Compare an earlier release with a later one. An empty list means the pair may be published.
pub fn check(previous: &Release, next: &Release) -> Vec<Finding> {
    let mut findings = Vec::new();
    if previous.taxonomy_version != next.taxonomy_version {
        findings.push(Finding {
            rule: Rule::Shape,
            message: format!(
                "the releases use different taxonomy versions ({} and {})",
                previous.taxonomy_version, next.taxonomy_version
            ),
        });
        return findings;
    }
    let k = previous.k.max(next.k);
    let small = |delta: i128| delta != 0 && delta.unsigned_abs() < u128::from(k);

    let total_delta = match (previous.records, next.records) {
        (Some(a), Some(b)) => Some(i128::from(b) - i128::from(a)),
        _ => None,
    };
    if let Some(delta) = total_delta.filter(|d| small(*d)) {
        findings.push(Finding {
            rule: Rule::Total,
            message: format!(
                "the record total changed by {} (fewer than k = {k}): the change would show how many records arrived or left",
                delta.unsigned_abs()
            ),
        });
    }

    let old_axes: BTreeMap<&str, _> = previous.axes.iter().map(|a| (a.axis.as_str(), a)).collect();
    for axis in &next.axes {
        let Some(old) = old_axes.get(axis.axis.as_str()) else {
            continue;
        };
        let old_cells: BTreeMap<&str, Option<u64>> = old
            .cells
            .iter()
            .map(|c| (c.term.as_str(), c.count))
            .collect();
        let mut hidden_in_both = false;
        let mut revealed: Vec<(&str, u64)> = Vec::new();
        let mut moved_in_shown: i128 = 0;
        for cell in &axis.cells {
            let Some(before) = old_cells.get(cell.term.as_str()) else {
                continue;
            };
            match (*before, cell.count) {
                (Some(a), Some(b)) => {
                    let delta = i128::from(b) - i128::from(a);
                    moved_in_shown += delta;
                    if small(delta) {
                        findings.push(Finding {
                            rule: Rule::Cell,
                            message: format!(
                                "{}.{} changed by {} (fewer than k = {k})",
                                axis.axis,
                                cell.term,
                                delta.unsigned_abs()
                            ),
                        });
                    }
                }
                (None, Some(b)) => revealed.push((cell.term.as_str(), b)),
                (None, None) => hidden_in_both = true,
                (Some(_), None) => findings.push(Finding {
                    rule: Rule::Withdrawn,
                    message: format!(
                        "{}.{} was published before and would now be hidden: the old value stays known and bounds what is hidden",
                        axis.axis, cell.term
                    ),
                }),
            }
        }
        if !revealed.is_empty() {
            let partition = old.sums_to_records && axis.sums_to_records;
            let mut bad = false;
            // A value shown now is also a cap on the old one (records were only added). On an
            // axis where every record has one term, the old hidden cells held `old_mass` between
            // them, so the cap is empty only if each new value is at least that.
            if partition {
                if let Some(old_mass) = hidden_mass(previous, old) {
                    bad |= revealed.iter().any(|(_, b)| i128::from(*b) < old_mass);
                }
            }
            // And a lower bound: the old value is at least the new one less the records that
            // arrived at it. If the new total is hidden, nobody can say how many arrived.
            if let Some(delta) = total_delta {
                let room = if partition {
                    delta - moved_in_shown
                } else {
                    delta
                }
                .max(0);
                let need: i128 = if partition {
                    revealed.iter().map(|(_, b)| i128::from(*b)).sum()
                } else {
                    revealed
                        .iter()
                        .map(|(_, b)| i128::from(*b))
                        .max()
                        .unwrap_or(0)
                };
                bad |= need > room;
            }
            if bad {
                for (term, _) in &revealed {
                    findings.push(Finding {
                        rule: Rule::Reveal,
                        message: format!(
                            "{}.{} was hidden before and would now be published: that would bound its old value",
                            axis.axis, term
                        ),
                    });
                }
            }
        }
        if hidden_in_both && old.sums_to_records && axis.sums_to_records {
            if let (Some(old_mass), Some(new_mass)) =
                (hidden_mass(previous, old), hidden_mass(next, axis))
            {
                let delta = new_mass - old_mass;
                if small(delta) {
                    findings.push(Finding {
                        rule: Rule::HiddenMass,
                        message: format!(
                            "on axis {} the hidden cells together changed by {} (fewer than k = {k}); a reader finds this by subtracting the published cells from the total",
                            axis.axis,
                            delta.unsigned_abs()
                        ),
                    });
                }
            }
        }
    }
    findings
}

/// Total minus the published cells: what the hidden cells hold, for an axis that sums to the total.
fn hidden_mass(release: &Release, axis: &super::AxisRelease) -> Option<i128> {
    let total = i128::from(release.records?);
    let shown: i128 = axis
        .cells
        .iter()
        .filter_map(|c| c.count)
        .map(i128::from)
        .sum();
    Some(total - shown)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aggregate::{AxisRelease, Cell, FORMAT};

    fn release(records: Option<u64>, cells: &[(&str, Option<u64>)]) -> Release {
        Release {
            format: FORMAT,
            taxonomy_version: "t".into(),
            k: 5,
            records,
            publishable: false,
            axes: vec![AxisRelease {
                axis: "a".into(),
                sums_to_records: true,
                cells: cells
                    .iter()
                    .map(|(t, c)| Cell {
                        term: (*t).into(),
                        count: *c,
                    })
                    .collect(),
            }],
        }
    }

    #[test]
    fn identical_releases_pass() {
        let r = release(Some(40), &[("x", Some(25)), ("y", Some(15))]);
        assert!(check(&r, &r).is_empty());
    }

    #[test]
    fn a_small_change_in_the_total_is_refused() {
        let a = release(Some(40), &[("x", Some(25)), ("y", Some(15))]);
        let b = release(Some(42), &[("x", Some(27)), ("y", Some(15))]);
        let rules: Vec<Rule> = check(&a, &b).iter().map(|f| f.rule).collect();
        assert!(rules.contains(&Rule::Total) && rules.contains(&Rule::Cell));
    }

    #[test]
    fn a_large_change_passes() {
        let a = release(Some(40), &[("x", Some(25)), ("y", Some(15))]);
        let b = release(Some(60), &[("x", Some(40)), ("y", Some(20))]);
        assert!(check(&a, &b).is_empty());
    }

    #[test]
    fn a_revealed_cell_is_refused_unless_it_fits_in_what_arrived() {
        let a = release(Some(40), &[("x", Some(36)), ("y", None), ("z", None)]);
        let b = release(Some(40), &[("x", Some(30)), ("y", Some(10)), ("z", None)]);
        assert!(check(&a, &b).iter().any(|f| f.rule == Rule::Reveal));
        let c = release(Some(55), &[("x", Some(36)), ("y", Some(12)), ("z", None)]);
        assert!(!check(&a, &c).iter().any(|f| f.rule == Rule::Reveal));
    }

    #[test]
    fn another_taxonomy_version_is_refused() {
        let a = release(Some(40), &[("x", Some(40))]);
        let mut b = a.clone();
        b.taxonomy_version = "u".into();
        assert_eq!(check(&a, &b)[0].rule, Rule::Shape);
    }
}
