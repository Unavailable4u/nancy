<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# ADR-0014: Aggregates, suppression and gap reports

- **Status:** proposed. **Not signed off.** *k* is a placeholder and no outside reviewer has tried to re-identify a record.
- **Date:** 2026-12-05
- **Decided by:** maintainer, on review of the Patch 18 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 18 guide](../patches/PATCH-18-aggregates.md) asks for counts by taxonomy value with suppression rules, and a generator for reports to legislators and regulators. Its fixed decisions: hide any cell below *k*; hide further cells so subtraction cannot reveal them; expect heavy suppression with small datasets and say plainly that the numbers are not representative; public cases and terms data need no suppression, reporter-derived records do. Its pitfall: percentages of tiny counts. [Red line 5](../security/red-lines.md) says no reporter-derived counts are published until the threshold is set.

The code was written by an AI assistant. That is why the tool errs towards refusing, and why the claims below are limited to what was tested.

## Decision
1. **One module, three commands.** `nancy aggregate build` counts the promoted records and writes a *release*; `check` compares two releases; `report` writes the report in English and Spanish. Records come from `Gate::records()`, which applies the same checks as `nancy promote audit` (a shredded record, a missing payload or a promotion written around the gate is counted separately and never opened further).
2. **What a release holds:** the record total and, for each taxonomy axis, each term with a count or *withheld*. **No percentage and no cross-tabulation of two axes.** A record carries several terms on an axis, so the counts of one axis can add up to more than the total.
3. **Primary suppression.** A count below *k*, zero included, is withheld. The total is withheld when it is below *k*.
4. **Complementary suppression.** Cells are hidden, in axis order, until each hidden cell below *k* could still be any value from 0 to *k*−1 for a reader who knows the exact sum of the axis, though Nancy never publishes that sum. The test is a closed form ([`suppress.rs`](../../src/aggregate/suppress.rs)). In axis order, not by smallest loss of information, so that the choice cannot depend on the values and leak through the choosing.
5. **A cell that holds almost every record** (total minus the cell is below *k*) is hidden too: it points at the few records that lack the term. This one is best effort: it is hidden, but the tests do not search for a way around it.
6. **An axis hidden whole with the total shown can still narrow its cells** (three cells each below 10 that add to 20 are each at least 2). When that can happen the total is withheld.
7. **Differencing check** ([`diff.rs`](../../src/aggregate/diff.rs)), using only what two releases publish: the total changes by 0 or at least *k*; a cell published in both changes by 0 or at least *k*; a cell published before is still published; a cell hidden before is shown only when what it would reveal fits inside the records that could have arrived at it, and is at least what the old hidden cells held between them; the hidden cells' sum changes by 0 or at least *k*; both use the same taxonomy version. `build --previous` runs the check and writes nothing if it fails.
8. **No stickiness.** I tried keeping a once-hidden cell hidden in the next release instead of refusing. The attacker search below found a new leak (hidden cells pinned to exactly *k*), so it was dropped. The cost: **a growing series is often refused**, because the new data would show cells the first release hid. See "What is not done".
9. **A release is a draft until *k* is set.** `DEFAULT_K` is 10, a conservative placeholder, not a decision (open question 35). `--k` can raise it, never lower it. `publishable` is `false` and nothing in the code sets it. Reports made from a draft carry a banner in both languages and different file names. `report` refuses a release that publishes a cell below its own *k*.
10. **Same input, same bytes.** No clock, random value or map order is in the output. The report has no date.
11. **The report** has the sections the guide names: findings, method, limits, gaps by regime, recommendations, appendix of public cases. The gaps section lists reviewed regime rows only, and says so when there are none (red line 8). The recommendations are a template; Nancy writes no advice. The appendix lists public cases as the repository holds them.
12. **Red line 5 is rewritten** (see the file): Nancy can now compute suppressed counts, but still publishes none while *k* is a placeholder.

## How it was tested
- Every table with 2 to 5 cells, up to 11 records and *k* of 2 to 4 (more than a thousand tables): the cells below *k* that are hidden can each still take every value from 0 to *k*−1, checked against a reader who tries every possible table. No violation.
- The same for pairs of releases (2 to 4 cells, up to 7 records, up to 6 added, *k* of 2 or 3), against a reader who knows records were only added: every pair the check passes narrows no hidden cell. Passing and refused pairs are both well over a hundred.
- Property tests (add-on C) on random counts: no published cell below *k*; the interval arithmetic for subtraction; byte-identical second runs; a total that moved by fewer than *k* is always refused.
- The ledger path end to end through the gate, with a shredded record and a promotion written around the gate left out.

## Consequences
- With a small dataset almost nothing is published. In the demo, 60 synthetic records at *k* = 10 publish 4 cells of 66. That is the design working, not a bug. The report says so and points to qualitative findings and consented case studies.
- Releases are not safe to combine with anything Nancy cannot see: an earlier release left out of `--previous`, the number of ledger entries (the anchored head shows it), or what a reader knows about one person. A reader who can see the total from elsewhere can narrow an axis the code hid whole (decision 6 only withholds Nancy's own copy).

## What is not done
- **Step 5 of the patch, an outside reader trying to re-identify records, has not happened.** The acceptance box stays empty. See [aggregate-threats.md](../security/aggregate-threats.md) for the brief.
- **The exhaustive searches are small.** They do not prove the rules for large tables, several terms per record, or releases of more than two. The closed form is argued, not machine-checked.
- **Records with several terms on an axis** are treated as if the reader may know the sum anyway, which is stronger than needed. Nothing was modelled for a reader who knows how many terms a record has.
- ***k* and the quasi-identifiers are not set.** Kamanau decides (open questions 35, 53).
- **Cells that are one record apart in meaning** (for example two terms that a reader can tell apart only by one person) are not modelled. Re-identification from real distributions needs the reviewer.
- **The Spanish in the report** is the drafter's; no native reader has seen it.
- **Nothing is hosted or sent.** The report is a pair of Markdown files.
