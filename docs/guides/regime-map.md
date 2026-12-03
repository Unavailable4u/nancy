<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Chile regime map: how to run it and how to review it

This guide covers [Patch 17](../patches/PATCH-17-regime-map.md). The reasons for each rule are in [ADR-0013](../decisions/ADR-0013-regime-map.md).

**The short version.** `regime/` holds a dated, sourced map of the Chilean rules that may bear on each kind of incident in the taxonomy, where the answer is unclear, and when the rules change. Each row is `unreviewed` until one of Kamanau's lawyers reviews it. Nancy publishes reviewed rows only. **Nothing is reviewed yet, so nothing is published.** Nothing here is legal advice.

## Commands

```bash
nancy regime validate                    # checks the three files; prints notes and open items
nancy regime build --out build/regime    # regime.json, index.en.html, index.es.html: reviewed rows only
nancy regime build --include-unreviewed --out build/regime-draft   # a DRAFT, to give to a reviewer
```

`validate` exits with code 1 and a list of problems if anything is wrong: an id that is not in the taxonomy, a row with no primary source, a bad date, a review record that does not fit, text in one language only, or a phrase that states a legal conclusion. `build` runs the same check first and writes nothing if it fails.

A draft is for reading, not for publishing. Its files have other names (`regime.draft.json`, `draft.en.html`, `draft.es.html`), a banner in English and Spanish, and `noindex`. It also shows each row's open items. Keep it local.

## The three files

| File | Holds |
|---|---|
| `regime/instruments.yaml` | The laws, regulations, bill and court decision the map refers to, each with its status and, if a law schedules one, a change date. |
| `regime/timeline.yaml` | Dated events: publication dates, the Supreme Court decision, the Agency's installation, the switch on 15 Oct 2027. |
| `regime/coverage.yaml` | One row per `harm_type` of the taxonomy, plus cross-cutting rows. Each says which instruments plausibly bear on it (on subject only) and where the answer is unclear. |

Every row has `as_of` (the date its facts were last checked), `sources`, `review` and, optionally, `open_items` (notes for the maintainers, never published). A source has a `kind`: `primary` (the law, the gazette, the decision, the legislature's own record), `official_summary` (an authority's own news item or report) or `secondary` (anyone else). `retrieved` is the date someone saw text from that address; `null` means nobody did.

## How a lawyer reviews a row

1. Open the draft page, or the YAML, and the row's primary sources.
2. Check each statement against the primary text. Where a note paraphrases a law, check the paraphrase. Check the Spanish.
3. Treat every `gap` as a question for you. Change it, delete it or confirm it. A gap says "analysis for lawyers to review" on the page for a reason.
4. Tell the maintainer what to change. The maintainer edits the row, clears its `open_items`, and records the review:

```yaml
    review:
      state: reviewed
      by: lawyer          # a role, never a name
      date: "2026-12-20"  # not earlier than the row's as_of
```

If the facts were re-checked, the maintainer also updates `as_of` first. `validate` refuses a review dated before the facts it covers.

A reviewed event or coverage row can only rest on instruments that are reviewed too. Review the instruments first.

## Things only a person can do

- **A bill's status.** Open the bill's page on the Chamber of Deputies' site, read the latest entry, and record `status_verified_on` and `status_verified_url` (a `camara.cl` address) on the bill's instrument row. The site blocks automated access, so Nancy cannot do it. The neurorights bill, Boletín 13.828-19, has not been verified.
- **Primary texts that have not been seen.** `validate` lists them as notes: rows whose primary source has `retrieved: null`. Open the text, then set the date.
- **The open items.** `validate` prints them as `todo:` lines.

## Adding a row

Copy a row of the same kind, give it a new snake_case id, fill both languages, add sources, and leave it `unreviewed`. Run `nancy regime validate`. Phrase a gap as a question, or as an analysis that says what a source says; do not say that something is, or is not, lawful, covered or regulated.

To tie an instrument to a term of the taxonomy's `regime` axis, set `regime_term`. To link it to the Externado database, set `externado` to the record ids in `taxonomy/v0/crosswalk/targets/externado.yaml`. Copy nothing from the database.

## What this does not do

- It does not say what the law is. It says what a source says, what may be relevant and what is unclear.
- It does not know when a source changes. Law 21.855 moved the date of the new data law ten days before this map was drafted. Read the as-of date on each row.
- It checks no web address and fetches nothing.
- It is not hosted anywhere.
