// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell suppression for one axis: primary suppression of cells below k, then complementary
//! suppression so that the hidden cells cannot be recovered by subtraction.
//!
//! The reader is assumed to know the exact sum of the axis, which Nancy does not publish, and to
//! know that every hidden cell is below k or was hidden to protect one. The rule kept is:
//! **every hidden cell that is below k must be able to hold any value from 0 to k−1**, whatever
//! the reader subtracts. [`audit_ok`] states it in closed form:
//!
//! * `H` is the set of hidden cells, `S` the sum of their true values, `p` the hidden cells below
//!   k and `s = |H| − p` the hidden cells at k or more (the complementary ones).
//! * If no hidden cell is below k, nothing needs protecting.
//! * The `s` complementary cells hold at least `k·s` between them, so the primaries hold at most
//!   `S − k·s`. That must leave room for one of them to be k−1: `S − k·s ≥ k − 1`.
//! * With no complementary cell (`s = 0`) the primaries hold exactly `S`; the reader could rule
//!   out the low values of a cell if `S` is more than `(|H|−1)·(k−1)`, because the other cells
//!   cannot reach it. So `S ≤ (|H|−1)·(k−1)` is needed.
//!
//! The algorithm hides the primary cells, then hides more cells **in axis order** (no choice
//! that depends on anything but the position, so the output is the same on every run) until
//! `audit_ok` holds or every cell is hidden. Hiding in axis order is not the choice that loses
//! the least information; it is the choice that cannot leak through the choosing.

/// Which cells to hide, given the true counts. `forced` are extra cells to hide even though they
/// are at k or more (a cell that holds nearly every record). Returns the counts to publish, with
/// `None` for a hidden cell.
pub fn suppress(values: &[u64], k: u64, forced: &[usize]) -> Vec<Option<u64>> {
    let mut hidden: Vec<bool> = values
        .iter()
        .enumerate()
        .map(|(i, v)| *v < k || forced.contains(&i))
        .collect();
    if hidden.iter().any(|h| *h) {
        let mut next = 0;
        while !audit_ok(values, &hidden, k) && !hidden.iter().all(|h| *h) {
            while hidden[next] {
                next += 1;
            }
            hidden[next] = true;
        }
    }
    values
        .iter()
        .zip(&hidden)
        .map(|(v, h)| (!h).then_some(*v))
        .collect()
}

/// The rule above, for the cells marked in `hidden`.
pub fn audit_ok(values: &[u64], hidden: &[bool], k: u64) -> bool {
    let mut count = 0u64;
    let mut sum = 0u64;
    let mut primaries = 0u64;
    for (v, h) in values.iter().zip(hidden) {
        if *h {
            count += 1;
            sum += v;
            if *v < k {
                primaries += 1;
            }
        }
    }
    if primaries == 0 {
        return true;
    }
    let secondaries = count - primaries;
    // `sum < k * secondaries` cannot happen when the secondaries are at least k, but a forced
    // cell is hidden with any value, so compare without subtracting below zero.
    if sum < k * secondaries + (k - 1) {
        return false;
    }
    !(secondaries == 0 && sum > (count - 1) * (k - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_with_nothing_small_is_published_whole() {
        assert_eq!(
            suppress(&[12, 30, 8], 5, &[]),
            vec![Some(12), Some(30), Some(8)]
        );
    }

    #[test]
    fn one_small_cell_drags_another_with_it() {
        // 3 is below 5. Hidden alone, the reader gets it by subtracting from the sum.
        let shown = suppress(&[3, 12, 30, 8], 5, &[]);
        assert_eq!(shown[0], None);
        assert!(
            shown.iter().filter(|c| c.is_none()).count() >= 2,
            "a lone hidden cell can be found by subtraction: {shown:?}"
        );
        assert!(shown.iter().flatten().all(|n| *n >= 5));
    }

    #[test]
    fn two_small_cells_may_hide_each_other() {
        // 1 and 3 hide together: their sum, 4, is k−1 and no more than 1·(k−1), so a reader who
        // subtracts learns only that the pair adds up to 4. Neither is pinned.
        let shown = suppress(&[1, 3, 40], 5, &[]);
        assert_eq!(shown, vec![None, None, Some(40)]);
    }

    #[test]
    fn everything_small_is_everything_hidden() {
        assert_eq!(suppress(&[0, 1, 2], 5, &[]), vec![None, None, None]);
    }

    #[test]
    fn a_pair_that_adds_up_too_little_or_too_much_takes_the_rest_with_it() {
        // 1 and 2 add up to 3, so a reader knows neither is 4: all three are hidden.
        assert_eq!(suppress(&[1, 2, 40], 5, &[]), vec![None, None, None]);
    }

    #[test]
    fn a_forced_cell_is_hidden() {
        let shown = suppress(&[40, 0, 0], 5, &[0]);
        assert_eq!(shown[0], None);
    }

    #[test]
    fn the_same_counts_give_the_same_cells() {
        let values = [3, 0, 17, 9, 1, 25, 6];
        assert_eq!(suppress(&values, 5, &[]), suppress(&values, 5, &[]));
    }
}
