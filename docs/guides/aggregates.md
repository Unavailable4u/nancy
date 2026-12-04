<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Aggregates and reports: how to run them and how to read them

This guide covers [Patch 18](../patches/PATCH-18-aggregates.md). The reasons for each rule are in [ADR-0014](../decisions/ADR-0014-aggregates.md).

**The short version.** `nancy aggregate` counts the records Nancy has promoted, hides every count that is small or could be worked out from the others, and writes the result as a *release*. A report for legislators and regulators is made from a release. **Today *k* is a placeholder, so every release and every report is a DRAFT and nothing may be quoted outside the project** ([red line 5](../security/red-lines.md)).

## Commands

```bash
# Count the promoted records and write a release. Needs the ledger, the stores and the KEK.
nancy aggregate build LEDGER --keystore KS --payloads PL --kek KEK --out build/aggregate/release.json

# Raise k (it can never go below the default):
nancy aggregate build LEDGER ... --k 15

# Compare with every release already published. Refuses, and writes nothing, if the pair is risky:
nancy aggregate build LEDGER ... --previous 2027-q1.json --previous 2027-q2.json

# The same check on two release files, for anyone who holds both:
nancy aggregate check 2027-q1.json 2027-q2.json

# The report, in English and Spanish, from a release:
nancy aggregate report release.json --out build/aggregate
```

`build` prints how many records it counted, how many promoted entries it could not count and why (shredded, or not backed by a valid record of the gate), how many cells it published and how many it withheld. `check` exits with code 1 and a list of reasons. `report` writes `report.draft.en.md` and `report.draft.es.md` while the release is a draft.

The counts before suppression are never written to a file.

## Reading a release

```json
{ "format": 1, "taxonomy_version": "0.1.0", "k": 10, "records": 60, "publishable": false,
  "axes": [ { "axis": "harm_type", "sums_to_records": false,
              "cells": [ { "term": "surveillance", "count": 30 },
                         { "term": "purpose_creep", "count": null } ] } ] }
```

- `count: null` is **withheld**. It does not mean zero, and it does not mean small: some cells are withheld only so that a small one cannot be worked out by subtraction.
- `records: null` means there are fewer than *k* records, or that showing the total would let a reader narrow a cell.
- A record carries each term it has, so the counts of an axis can add up to more than `records`. `sums_to_records` says when they add up exactly.
- No percentage appears anywhere, on purpose: a percentage of a small count is the count.

## What to expect with few records

Almost nothing is published. With fewer than *k* records the release holds no number at all. With 60 synthetic records and *k* = 10, 4 cells of 66 were shown. Do not lower *k* to see more. The report says that the numbers are not representative and points to qualitative findings and consented case studies.

## Publishing more than one release

Each release is checked alone when it is made. Two releases can still reveal what each hides, for example a total that moved by 3, or a cell hidden before and shown now. **Give `--previous` every release already published.** Nancy cannot see one you leave out.

Expect refusals. The rules are strict on purpose and a growing series is often refused, because new data would show a cell the first release hid. Nancy has no way to publish more in that case. A person decides, with the reviewer, how to proceed (for example, a new series with a new threshold and an explanation). The check only ever refuses; it never makes a release safe.

## The report

Sections: findings, method, limits, gaps by regime, recommendations, appendix of public cases.

- **Gaps by regime** lists rows of the [regime map](regime-map.md) that a lawyer has reviewed. None has been, so the section says so.
- **Recommendations** is a template. Nancy writes no advice; people at Kamanau fill it in, and a lawyer reads anything about the law.
- **Appendix** lists the public cases. They are public court and regulator records and need no suppression.
- The Spanish is the drafter's and no native reader has seen it. The Spanish report says so.

## Before anything is published

1. Kamanau sets *k* and records the decision (open questions 35 and 53). Until then every release is `publishable: false`.
2. An outside reader tries to re-identify records ([brief](../security/aggregate-threats.md)). That step is **not done**.
3. A lawyer reads the report's sections on the law.
4. A native Spanish reader reads the Spanish.
5. The person publishing keeps the list of every release and passes it to `--previous`.
