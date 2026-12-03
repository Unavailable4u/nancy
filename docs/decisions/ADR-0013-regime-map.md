<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# ADR-0013: Chile regime map

- **Status:** proposed. **Not signed off.** No lawyer has reviewed any row.
- **Date:** 2026-12-03
- **Decided by:** maintainer, on review of the Patch 17 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 17 guide](../patches/PATCH-17-regime-map.md) asks for a dated, sourced map of which Chilean rules cover which kinds of incident, where they fall between regimes, and the switch from the old data law to the new one. Its fixed decisions: facts about law come from primary sources and Kamanau's lawyers, not from summaries or from the assistant; instruments are linked from the Externado database, not copied; every statement carries an "as of" date. Its pitfall: presenting a gap as a legal conclusion. [Red line 8](../security/red-lines.md) forbids shipping legal content before Kamanau's lawyers have reviewed it.

The map was drafted on 2026-12-03 by an AI assistant, with web searches, and no lawyer. That is the reason for most of the decisions below: the tool must make it hard to publish what a lawyer has not read.

## Decision
1. **Three data files**, `regime/instruments.yaml`, `regime/timeline.yaml` and `regime/coverage.yaml`, licensed CC-BY-4.0 like the taxonomy. Every row has an `as_of` date, `sources` and a `review` record.
2. **Review is a record on the row**: `state: reviewed`, `by: lawyer` (a role, never a name) and a date not earlier than the row's `as_of`. Rows start `unreviewed`. A reviewed row may have no open items.
3. **`nancy regime build` publishes reviewed rows only.** A reviewed event or coverage row may not rest on an unreviewed instrument, so a published page never points at a withheld row. `--include-unreviewed` writes a **draft**: other file names, a banner in both languages, `noindex`. Today every row is unreviewed, so the published build is empty and says so.
4. **Sources have a kind** (`primary`, `official_summary`, `secondary`). Every row needs a primary source or an official summary; a reviewed row needs a primary source. `retrieved` is the date a person saw text from that address; a reviewed row's primary sources must have one. Nancy checks no address and cannot tell whether a source has changed.
5. **A bill's status is read on the Chamber's site by a person.** A bill row cannot be reviewed without `status_verified_on` and a `camara.cl` address. The neurorights bill's page could not be opened by the drafter, so its status is **not** verified (Patch 17 acceptance box 3 stays open).
6. **A gap is a `question` or an `analysis`, never a conclusion.** `plausibly_covered_by` is a match on subject only. A list of words that state a conclusion in either language (`is illegal`, `vacío legal`, `no está regulado`, and so on) fails validation. It is a net with holes, like [`claims-lint`](../../scripts/claims-lint.sh); the lawyer's review is the real check. The shipped rows say "subject match" wherever the drafter has not read the provision.
7. **Every kind of incident needs a row.** Each term of the taxonomy's `harm_type` axis must be named by at least one coverage row. Two cross-cutting rows hold the gaps the guide names (inferred mental data from non-medical products) and the period before the switch.
8. **The switch is on the timeline.** An instrument with a `scheduled_change` must have a timeline event on that date. The date, **15 October 2027**, comes from Law 21.855 (Diario Oficial, 23 Nov 2026), which replaced 1 December 2026.
9. **Externado is linked, not copied.** An instrument may name record ids from the local list in the taxonomy (`crosswalk/targets/externado.yaml`, [ADR-0007](ADR-0007-crosswalks.md)); the page links to the record.
10. **The taxonomy is not changed.** The regime axis has no term for Law 21.855, so no case can cite it yet. That is [open question 46](../open-questions-for-kamanau.md).

## Consequences
- Until a lawyer reviews rows, `regime/` is a drafting aid and the published output is empty. The demo and CI check that the published file never holds an unreviewed row.
- The law moved just before this patch: Law 21.855 was published on 23 Nov 2026, ten days before the drafting. A reviewed row can go stale. Each row shows its as-of date, and re-review is [open question 49](../open-questions-for-kamanau.md).
- Text in two languages doubles the review. The Spanish is the drafter's and awaits a native legal reader (`es_review: pending`, shown on the pages).

## What is not done
- **No lawyer has reviewed anything.** The acceptance box "Lawyer review recorded for published rows" is empty because nothing is published.
- **The Chamber's page for Boletín 13.828-19 has not been opened.** Its status comes from search snippets, one of them undated.
- Several primary texts were seen only as search snippets or not at all: Law 19.496, the Emotiv judgment (copy hosted by UC), the provisions of Law 21.719 on sensitive and biometric data, anonymisation, automated decisions and security incidents, and the 2024 health-authority document on the Emotiv product. The rows say so under `open_items`.
- Labour law, criminal procedure and health-data law are not in the map.
- A new slate for the Agency's council was reported by the press on 1 Dec 2026; no Senate page for it was found, so it is an open item and not a timeline event.
- Nothing is hosted. The pages are files.
