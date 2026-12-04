// SPDX-License-Identifier: AGPL-3.0-or-later
//! Aggregates, suppression and the differencing check (Patch 18). Everything here is synthetic.
//!
//! What these tests pin, by the patch's acceptance list and add-on C:
//!
//! * no published cell is below k, for datasets of every size, with complementary suppression;
//! * no hidden cell can be found by subtraction (checked by brute force against a reader who
//!   knows the exact sum, and by interval arithmetic on random tables);
//! * a second run gives the same bytes;
//! * a second release from slightly changed data never reveals a cell the first one hid, or the
//!   differencing check refuses the pair.
//!
//! Tables are one axis of up to a few cells, so the attacker can try every possible table.

use std::collections::BTreeSet;
use std::path::Path;

use nancy::aggregate::diff::{check, Rule};
use nancy::aggregate::suppress::{audit_ok, suppress};
use nancy::aggregate::{count, release, AxisCounts, Counts, Release, DEFAULT_K, MIN_K};
use nancy::ledger::{ActorRole, CaseId, EventType, Hex32, Ledger};
use nancy::lifecycle::record_transition;
use nancy::promotion::{Form, Gate};
use nancy::shred::{shred_record, Kek, KeyStore, PayloadStore, RecordId};
use nancy::taxonomy::build::{compile, CompiledTaxonomy};
use proptest::prelude::*;
use serde_json::{json, Value};

// ------------------------------------------------------------------------ helpers

/// One axis whose cells are `values`. `records` is the total the reader is told.
fn counts(values: &[u64], records: u64) -> Counts {
    Counts {
        records,
        axes: vec![AxisCounts {
            axis: "axis".into(),
            terms: values
                .iter()
                .enumerate()
                .map(|(i, v)| (format!("t{i}"), *v))
                .collect(),
        }],
    }
}

/// A table whose cells add up to the total: every record has exactly one term.
fn partition(values: &[u64], k: u64) -> Release {
    release(&counts(values, values.iter().sum()), "t", k)
}

fn shown(release: &Release) -> Vec<Option<u64>> {
    release.axes[0].cells.iter().map(|c| c.count).collect()
}

/// Every way to split `n` records over `m` cells.
fn compositions(n: u64, m: usize) -> Vec<Vec<u64>> {
    if m == 0 {
        return if n == 0 { vec![vec![]] } else { vec![] };
    }
    if m == 1 {
        return vec![vec![n]];
    }
    let mut all = Vec::new();
    for first in 0..=n {
        for mut rest in compositions(n - first, m - 1) {
            let mut v = vec![first];
            v.append(&mut rest);
            all.push(v);
        }
    }
    all
}

/// A reader who knows the total, the published cells, and which hidden cells are below k and
/// which are not. Returns, for every hidden cell below k, the values it could still hold.
fn possible_values(
    truth: &[u64],
    published: &[Option<u64>],
    k: u64,
) -> Vec<(usize, BTreeSet<u64>)> {
    let n: u64 = truth.iter().sum();
    let mut seen: Vec<(usize, BTreeSet<u64>)> = published
        .iter()
        .enumerate()
        .filter(|(i, p)| p.is_none() && truth[*i] < k)
        .map(|(i, _)| (i, BTreeSet::new()))
        .collect();
    for w in compositions(n, truth.len()) {
        let fits = (0..truth.len()).all(|i| match published[i] {
            Some(p) => w[i] == p,
            None => (w[i] < k) == (truth[i] < k),
        });
        if fits {
            for (i, set) in &mut seen {
                set.insert(w[*i]);
            }
        }
    }
    seen
}

// ------------------------------------------------------------------------ the ledger, end to end

struct Rig {
    _dir: tempfile::TempDir,
    ledger: Ledger,
    keys: KeyStore,
    payloads: PayloadStore,
    taxonomy: CompiledTaxonomy,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let ledger = Ledger::init(dir.path().join("t.ledger.jsonl")).unwrap();
        let keys = KeyStore::create(dir.path().join("keys"), Kek::generate().unwrap()).unwrap();
        let payloads = PayloadStore::create(dir.path().join("payloads")).unwrap();
        Rig {
            _dir: dir,
            ledger,
            keys,
            payloads,
            taxonomy: compile(Path::new("taxonomy/v0")).expect("the shipped taxonomy compiles"),
        }
    }

    fn gate(&self) -> Gate<'_> {
        Gate::new(&self.ledger, &self.keys, &self.payloads, &self.taxonomy)
    }

    /// Promote one synthetic record. The gate wants a second approver every time and an override
    /// when the combination is still rare, so try without one first.
    fn promote(&self, harm: &str, context: &str, group: &str) -> CaseId {
        let case = CaseId::random().unwrap();
        for event in [EventType::Reported, EventType::Triaged] {
            record_transition(
                &self.ledger,
                &self.keys,
                &self.payloads,
                case,
                event,
                ActorRole::Custodian,
            )
            .unwrap();
        }
        let form = |overrides: Value| {
            json!({
                "occurred_period": "2026-03",
                "affected_group": [group],
                "consent_quality": ["bundled_in_terms"],
                "context": [context],
                "data_layer": ["derived_metric"],
                "harm_status": ["realized"],
                "harm_type": [harm],
                "permanence": ["functional"],
                "regime": ["law_19628"],
                "remedy_status": ["none_sought"],
                "right_affected": ["mental_privacy"],
                "checklist": {
                    "public_matter": "no", "small_employer": "no", "unique_public_timing": "no"
                },
                "decision": {"overrides": overrides, "second_approval": {"role": "custodian"}}
            })
        };
        for overrides in [json!([]), json!(["rare_combination"])] {
            let parsed = Form::parse(&self.taxonomy, &form(overrides)).unwrap();
            if self
                .gate()
                .promote(case, ActorRole::Recipient, &parsed)
                .is_ok()
            {
                return case;
            }
        }
        panic!("the synthetic record could not be promoted");
    }

    fn release(&self, k: u64) -> Release {
        let found = self.gate().records().unwrap();
        release(
            &count(&self.taxonomy, &found.records),
            &self.taxonomy.version,
            k,
        )
    }
}

/// Seed `n` records: `a` of one kind, the rest of another, so the counts differ by size.
fn seed(rig: &Rig, n: usize) -> Vec<CaseId> {
    (0..n)
        .map(|i| match i % 3 {
            0 | 1 => rig.promote("surveillance", "workplace", "worker"),
            _ => rig.promote("commercialization", "research", "adult_consumer"),
        })
        .collect()
}

#[test]
fn the_gate_gives_only_valid_unshredded_records() {
    let rig = Rig::new();
    let cases = seed(&rig, 4);
    let found = rig.gate().records().unwrap();
    assert_eq!((found.promoted, found.records.len()), (4, 4));
    // Shred one: it is no longer a record. A promotion written around the gate is not one either.
    shred_record(
        &rig.ledger,
        &rig.keys,
        &rig.payloads,
        &RecordId::new(cases[0], promoted_seq(&rig, cases[0])),
        ActorRole::Custodian,
    )
    .unwrap();
    let around = CaseId::random().unwrap();
    rig.ledger
        .append(
            around,
            EventType::Promoted,
            ActorRole::Custodian,
            Hex32::ZERO,
        )
        .unwrap();
    let found = rig.gate().records().unwrap();
    assert_eq!(found.promoted, 5);
    assert_eq!(found.shredded, 1);
    assert_eq!(found.not_counted, 1);
    assert_eq!(found.records.len(), 3);
}

fn promoted_seq(rig: &Rig, case: CaseId) -> u64 {
    rig.ledger
        .entries()
        .unwrap()
        .iter()
        .find(|e| e.case_id == case && e.event_type == EventType::Promoted)
        .unwrap()
        .seq
}

#[test]
fn datasets_of_every_size_publish_no_cell_below_k() {
    let rig = Rig::new();
    let mut done = 0;
    for target in [0usize, 1, 5, 12, 40] {
        seed(&rig, target - done);
        done = target;
        for k in [2, 5, DEFAULT_K, 25] {
            let r = rig.release(k);
            assert!(r.no_cell_below_k(), "{target} records, k = {k}");
            if r.records.is_some() {
                assert!(target as u64 >= k.max(MIN_K));
            }
            if r.records.is_none() {
                assert_eq!(r.cell_counts().0, 0, "nothing is published below k records");
            }
        }
    }
    // With a small dataset nearly everything is withheld, as the patch expects.
    let small = rig.release(DEFAULT_K);
    let (shown, hidden) = small.cell_counts();
    assert!(hidden > shown);
}

#[test]
fn a_second_run_gives_the_same_bytes() {
    let rig = Rig::new();
    seed(&rig, 30);
    assert_eq!(rig.release(3).to_json(), rig.release(3).to_json());
}

#[test]
fn a_release_is_a_draft_and_holds_no_percentage() {
    let rig = Rig::new();
    seed(&rig, 30);
    let r = rig.release(3);
    assert!(
        !r.publishable,
        "nothing sets publishable until Kamanau sets k"
    );
    let text = r.to_json();
    assert!(!text.contains('%') && !text.contains("percent") && !text.contains("share"));
    assert_eq!(Release::from_json(&text).unwrap(), r);
}

#[test]
fn k_below_the_minimum_is_raised() {
    let r = partition(&[40, 40], 0);
    assert_eq!(r.k, MIN_K);
    assert!(r.no_cell_below_k());
}

#[test]
fn a_bad_release_file_is_refused_without_quoting_it() {
    let err = Release::from_json("{\"format\": 1, \"secret\": \"abc\"}").unwrap_err();
    assert!(!err.contains("abc"), "{err}");
    let err = Release::from_json("{\"format\": 99, \"taxonomy_version\": \"t\", \"k\": 5, \"records\": null, \"publishable\": false, \"axes\": []}")
        .unwrap_err();
    assert!(err.contains("not supported"), "{err}");
}

// ------------------------------------------------------------------------ complementary suppression

#[test]
fn no_hidden_cell_can_be_found_by_subtraction_in_any_small_table() {
    let mut tables = 0;
    for k in 2..=4u64 {
        for m in 2..=5usize {
            for n in k..=11u64 {
                for truth in compositions(n, m) {
                    let published = suppress(&truth, k, &[]);
                    if published.iter().all(Option::is_none)
                        || published.iter().all(Option::is_some)
                    {
                        continue;
                    }
                    tables += 1;
                    assert!(published.iter().flatten().all(|v| *v >= k), "{truth:?}");
                    for (i, values) in possible_values(&truth, &published, k) {
                        let all: BTreeSet<u64> = (0..k).collect();
                        assert_eq!(
                            values, all,
                            "cell {i} of {truth:?} (k = {k}) is narrowed to {values:?}: {published:?}"
                        );
                    }
                }
            }
        }
    }
    assert!(tables > 1000, "the search covered {tables} tables");
}

#[test]
fn the_closed_form_agrees_with_the_brute_force_search() {
    // `audit_ok` is what the suppression stops at. If it said yes where the brute force finds a
    // narrowed cell, the test above would fail; this checks the other direction for the tables
    // the algorithm hides with: the first hidden set that passes is the one it returns.
    for k in 2..=3u64 {
        for truth in compositions(9, 4) {
            let published = suppress(&truth, k, &[]);
            let hidden: Vec<bool> = published.iter().map(Option::is_none).collect();
            if hidden.iter().any(|h| *h) && !hidden.iter().all(|h| *h) {
                assert!(audit_ok(&truth, &hidden, k));
            }
        }
    }
}

proptest! {
    /// Add-on C: no published cell below k, with complementary suppression, on any counts,
    /// including axes where a record carries several terms.
    #[test]
    fn no_published_cell_is_below_k(
        values in proptest::collection::vec(0u64..60, 1..14),
        extra in 0u64..40,
        k in 0u64..30,
    ) {
        let records = values.iter().copied().max().unwrap_or(0) + extra;
        let r = release(&counts(&values, records), "t", k);
        prop_assert!(r.no_cell_below_k());
        prop_assert!(r.k >= MIN_K);
    }

    /// Add-on C: no suppressed cell below k is recoverable by subtraction. By interval
    /// arithmetic: the cells hidden because they are small must each be able to hold any value
    /// from 0 to k-1, whatever the reader subtracts from the sum.
    #[test]
    fn no_hidden_cell_is_recoverable_by_subtraction(
        values in proptest::collection::vec(0u64..40, 2..14),
        k in 2u64..12,
    ) {
        let published = suppress(&values, k, &[]);
        let hidden: Vec<usize> = (0..values.len()).filter(|i| published[*i].is_none()).collect();
        // An axis hidden whole is covered by the total's rule, tested below.
        prop_assume!(hidden.len() < values.len());
        let small: Vec<usize> = hidden.iter().copied().filter(|i| values[*i] < k).collect();
        if !small.is_empty() {
            let sum: u64 = hidden.iter().map(|i| values[*i]).sum();
            let others = (hidden.len() - small.len()) as u64; // hidden cells at k or more
            // Highest a small cell can be: what is left after the others take at least k each.
            let highest = (sum - k * others).min(k - 1);
            prop_assert!(sum >= k * others && highest == k - 1, "a small cell cannot reach k-1");
            // Lowest: with no cell at k or more to absorb the sum, the other small cells top out
            // at k-1 each, and the rest of the sum must sit in this one.
            if others == 0 {
                let lowest = sum.saturating_sub((small.len() as u64 - 1) * (k - 1));
                prop_assert_eq!(lowest, 0, "a small cell cannot be 0");
            }
        }
    }

    /// Add-on C: the same counts give the same bytes.
    #[test]
    fn a_second_run_is_byte_identical(
        values in proptest::collection::vec(0u64..40, 1..12),
        k in 2u64..12,
    ) {
        let c = counts(&values, values.iter().sum());
        prop_assert_eq!(release(&c, "t", k).to_json(), release(&c, "t", k).to_json());
    }

    /// A pair whose totals differ by fewer than k records is refused.
    #[test]
    fn a_small_change_in_the_total_is_always_refused(
        values in proptest::collection::vec(10u64..40, 2..8),
        k in 2u64..10,
        bump in 1u64..9,
    ) {
        prop_assume!(bump < k);
        let mut more = values.clone();
        more[0] += bump;
        let findings = check(&partition(&values, k), &partition(&more, k));
        prop_assert!(findings.iter().any(|f| f.rule == Rule::Total));
    }
}

// ------------------------------------------------------------------------ differencing

/// A reader who holds both releases, knows records were only added (never removed), and knows
/// which hidden cells are below k. Returns the cells of the first release that are hidden, were
/// below k, and can no longer hold every value from 0 to k-1.
fn narrowed_by_the_second(v1: &[u64], v2: &[u64], k: u64) -> Vec<usize> {
    let (rel1, rel2) = (partition(v1, k), partition(v2, k));
    let (r1, r2) = (shown(&rel1), shown(&rel2));
    // A table hidden whole shows nothing but the total, which Nancy then withholds (the rule
    // tested in `a_table_hidden_whole_withholds_the_total_when_it_would_narrow_a_cell`); a reader
    // who learns the total elsewhere is outside what this test models.
    if r1.iter().all(Option::is_none) || r2.iter().all(Option::is_none) {
        return Vec::new();
    }
    let (n1, n2) = (v1.iter().sum::<u64>(), v2.iter().sum::<u64>());
    let class = |truth: &[u64], published: &[Option<u64>], w: &[u64]| {
        (0..truth.len()).all(|i| match published[i] {
            Some(p) => w[i] == p,
            None => (w[i] < k) == (truth[i] < k),
        })
    };
    let first: Vec<Vec<u64>> = compositions(n1, v1.len())
        .into_iter()
        .filter(|w| class(v1, &r1, w))
        .collect();
    let second: Vec<Vec<u64>> = compositions(n2, v2.len())
        .into_iter()
        .filter(|w| class(v2, &r2, w))
        .collect();
    let mut seen: Vec<BTreeSet<u64>> = vec![BTreeSet::new(); v1.len()];
    for a in &first {
        if second.iter().any(|b| a.iter().zip(b).all(|(x, y)| x <= y)) {
            for (i, set) in seen.iter_mut().enumerate() {
                set.insert(a[i]);
            }
        }
    }
    (0..v1.len())
        .filter(|i| r1[*i].is_none() && v1[*i] < k && seen[*i].len() < k as usize)
        .collect()
}

#[test]
fn a_pair_the_check_passes_never_narrows_a_hidden_cell_in_any_small_case() {
    let mut passed = 0;
    let mut refused = 0;
    for k in 2..=3u64 {
        for m in 2..=4usize {
            for n1 in k..=7u64 {
                for v1 in compositions(n1, m) {
                    for added in 0..=6u64 {
                        for extra in compositions(added, m) {
                            let v2: Vec<u64> = v1.iter().zip(&extra).map(|(a, b)| a + b).collect();
                            let (a, b) = (partition(&v1, k), partition(&v2, k));
                            if !check(&a, &b).is_empty() {
                                refused += 1;
                                continue;
                            }
                            passed += 1;
                            let narrowed = narrowed_by_the_second(&v1, &v2, k);
                            assert!(
                                narrowed.is_empty(),
                                "k = {k}: {v1:?} then {v2:?} narrows cells {narrowed:?}; releases {:?} then {:?}",
                                shown(&a),
                                shown(&b)
                            );
                        }
                    }
                }
            }
        }
    }
    assert!(
        passed > 100 && refused > 100,
        "passed {passed}, refused {refused}"
    );
}

proptest! {
    /// Add-on C: a second release from slightly changed data never reveals a cell the first hid,
    /// or the check refuses the pair. Larger tables than the exhaustive test, checked by the
    /// same reader on a random sample.
    #[test]
    fn a_second_release_never_reveals_what_the_first_hid(
        v1 in proptest::collection::vec(0u64..6, 3..5),
        extra in proptest::collection::vec(0u64..4, 3..5),
        k in 2u64..4,
    ) {
        let m = v1.len().min(extra.len());
        let v1 = &v1[..m];
        let v2: Vec<u64> = v1.iter().zip(&extra).map(|(a, b)| a + b).collect();
        prop_assume!(v1.iter().sum::<u64>() >= k);
        if check(&partition(v1, k), &partition(&v2, k)).is_empty() {
            prop_assert!(narrowed_by_the_second(v1, &v2, k).is_empty());
        }
    }
}

#[test]
fn a_cell_hidden_before_is_not_published_in_a_release_that_adds_nothing() {
    // 4 is hidden at k = 5. If one record arrives and the cell turns 5, publishing it would say
    // the old value was 4.
    let before = partition(&[4, 30, 30], 5);
    let after = partition(&[5, 30, 30], 5);
    assert_eq!(shown(&before)[0], None);
    let findings = check(&before, &after);
    assert!(!findings.is_empty(), "{:?}", shown(&after));
}

#[test]
fn the_check_works_on_published_files_alone() {
    let a = partition(&[30, 30, 30], 5);
    let b = Release::from_json(&a.to_json()).unwrap();
    assert!(check(&a, &b).is_empty());
}

#[test]
fn a_table_hidden_whole_withholds_the_total_when_it_would_narrow_a_cell() {
    // Three cells, each below k = 10, adding to 20: shown the total, a reader knows each is at
    // least 2.
    let r = release(&counts(&[8, 7, 5], 20), "t", 10);
    assert!(shown(&r).iter().all(Option::is_none));
    assert_eq!(r.records, None);
    // The same size with a large cell: the large one stays hidden as a complement, and nothing
    // below k is published.
    let r = release(&counts(&[2, 18], 20), "t", 10);
    assert!(r.no_cell_below_k());
}
