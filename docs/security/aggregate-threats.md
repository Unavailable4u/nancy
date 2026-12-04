<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Aggregate release: the re-identification threat review (Patch 18)

- **Status:** drafted by the maintainer's AI assistant, **not reviewed by anyone outside the project.** Threat [I1](threat-model.md) stays rated high at launch.
- This note is Patch 18 step 4. Step 5, an outside reader who tries to re-identify records, is a human step and **has not happened**.

## What a release can give an attacker

A release shows, per taxonomy term, how many promoted records carry it, with small counts hidden. A reader may also hold:

| Knowledge | What it adds |
|---|---|
| The total number of ledger entries (the anchored head shows it) | The record total, even where a release withholds it. An axis hidden whole can then be narrowed. |
| Earlier releases | Differences between releases. The check covers only releases it is given. |
| Public cases, news, court records | A guess that a rare combination is one known matter. Counts of one axis do not give combinations, but a term held by 10 records may be held by one known employer's workers. |
| What a person knows about one reporter | Whether that person's record is in the count at all: "no cell below *k*" protects against reading a small group, not against confirming membership. |
| The taxonomy and the algorithm (public code) | Which cells were hidden for being small and which only as complements. The rules assume this. |

## What the design does and does not cover

| Risk | Covered by | Left open |
|---|---|---|
| A cell below *k* is shown | Primary suppression, tested for every size of dataset | None known |
| A hidden cell is found by subtraction | Complementary suppression, searched exhaustively for small tables | Large tables and several terms per record are argued, not searched |
| Two releases reveal a hidden cell or a small change | The differencing check, searched exhaustively for small pairs | Releases left out of `--previous`; series of three or more; records removed as well as added |
| Percentages of tiny counts | None are produced | None |
| Rare combinations | Releases hold one axis at a time, so no combination is published | Several axes read together by someone who knows the data's structure |
| *k* too low | *k* is a placeholder, releases are drafts | Kamanau sets it (open question 53) |
| A reader who knows the total from elsewhere | Total withheld by Nancy in the cases the code finds | The reader can still narrow an axis hidden whole |
| A report that says more than the release | The report is made from the release only and refuses one with a cell below its *k* | Prose in the recommendations, written by people, can name a detail; people read it |
| Qualitative findings and case studies | Not aggregates: they fall under the promotion gate and consent | Review them as records, not as counts |

## Real distributions

Real incidents will not be spread evenly. Expect a few terms to hold most records and many to hold none or one. That is the case Nancy handles worst: one dominant cell, many tiny ones, and a total that is public elsewhere. The exhaustive search drew every table of a given size equally; real data is lopsided. This needs a human with data in mind, which is the reason for step 5.

## Brief for the outside reader (about an hour)

You get the code, a synthetic ledger and the releases from [`examples/aggregate_demo.sh`](../../examples/aggregate_demo.sh), and nothing real.

1. From a release or a pair of releases, find a hidden cell's value, or a record's membership, using only what the release shows plus what the table above says a reader may hold.
2. Say what extra knowledge made it possible, and whether a reasonable attacker has it.
3. Propose a data distribution (a small number of terms, one dominant) for which the algorithm leaks.
4. Say which claim in [ADR-0014](../decisions/ADR-0014-aggregates.md) is stronger than the evidence.

Record the result in [`review-log.md`](review-log.md). Do not tick the Patch 18 acceptance box "Re-identification review done" until a real entry exists.
