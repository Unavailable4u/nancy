<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Status and fellowship plan

**Written 2026-12-06, from commit `42752cf` (last commit 2026-12-05).** This page says, part by part,
what is finished, what is partly finished and what is waiting, what has not been started, and what
is planned for the fellowship. It is meant to be read by someone who has never seen the project and
wants to judge how much work has been done and how much is left.

It holds facts and a proposed plan. It is not the text of any application. Every number that comes
from a command is in [`loi/evidence.md`](loi/evidence.md) with the command that produced it.

## Read this first

- Everything runs on **synthetic data and public records**. There is no deployment, no user and no
  real report. Nancy is **not ready for real reports** ([why](operations/README.md#before-any-real-data)).
- "Built" does not mean "reviewed". Almost everything below has had **no outside reader**: no
  independent security review, no lawyer, no native Spanish reader, no host staff member.
- The fellowship plan is a **proposal**, to be revised with the host organisation.

If you have ten minutes: read the [README](../README.md), then this page, then run `make demo`
(about a minute after the first build). The last line should start with `PASS:`; one step of twelve
is skipped on purpose (see [Not started](#3-not-started)).

## How the four labels are used

| Label | Meaning |
|---|---|
| **Done** | Built, covered by tests, and part of `make demo` or CI. What it does not do is a limit of the design, written down, not missing work. |
| **Partly done** | The software or text exists, but a named person or step must happen before it can be used for real or published. The "Waits on" column says who. |
| **Not started** | A design or guide exists. No working code or content. |
| **Fellowship plan** | What is proposed for the fellowship year, in [section 5](#5-fellowship-plan-proposed). |

At a glance: **7 done, 13 partly done, 9 not started.**

## 1. Done

| # | What | Where | Evidence it works | Limit written down |
|---|---|---|---|---|
| D1 | Verification sprint: a register of facts, each marked checked, secondary-only, unknown or in conflict | [`research/verified-facts.md`](research/verified-facts.md) | Patch 01; corrections are dated in the file | Some facts stay unknown, each with a reason |
| D2 | Taxonomy validator and compiler | `src/taxonomy/`, [`tests/golden/`](../tests/golden/) | Demo steps 1 and 4: the build writes 16 files and a second build is byte-identical | Checks structure, not whether the terms are right (see P1) |
| D3 | Case schema and validator | `schemas/`, `src/cases/` | Demo step 2; the coding rules fail in CI | Checks form, not truth of the sources (see P2) |
| D4 | Hash-chained case ledger, a Rust verifier and a second, independent verifier in Python | `src/ledger/`, `scripts/verify_ledger.py`, [guarantees](security/ledger-guarantees.md) | Changed, deleted and reordered entries are detected; both verifiers agree on every one of 14,039 damaged copies | Shows tampering, not authorship or time; cutting entries off the end shows only against an anchored head |
| D5 | Crypto-shredding: per-record keys, key store, payload store | `src/shred/`, [limits](security/shredding-limits.md) | Demo step 6: a shredded record is unreadable and the ledger still verifies | **Not legal deletion**; that is a question for lawyers (open question 7) |
| D6 | Repository guardrails: a check for forbidden files, a check for over-strong claims, a dependency policy, CI | `scripts/`, `deny.toml`, `.github/workflows/ci.yml` | `make check` | Guards, not a security review |
| D7 | One-command demo and honest README limits | `examples/demo_all.sh`, [README](../README.md#what-nancy-does-not-do) | `make demo` ends with `PASS: 11 of 12 steps ran, 1 skipped` | Synthetic data only; the Spanish summary is machine-translated and says so |

## 2. Partly done

All of these are **built as tooling or drafts**. None may be used for real data or published until
the "Waits on" column is done. Open question numbers refer to [`open-questions-for-kamanau.md`](open-questions-for-kamanau.md).

| # | What | What exists | What is missing | Waits on |
|---|---|---|---|---|
| P1 | Taxonomy content, v0.1.0 (Patch 03) | 10 axes, 66 terms, English and Spanish for every label and definition | All 66 terms are `draft`; Spanish review is 0 of 66; 7 legal-term markers are open; scope (neural only, or mental and biometric) is undecided | Kamanau (Q1, Q23 to Q27); a native Spanish legal reader (Q14, Q25) |
| P2 | Public case seed set (Patch 04) | 3 cases coded from 7 public sources | 0 of 7 sources have a recorded hash or archive link; 2 of 3 cases have limited public information; some court-case identifiers disagree between sources | Kamanau's permission to use the cases (Q13); a check on pjud.cl (Q12) |
| P3 | Threat model, data-protection design, 17 red lines (Patch 02) | Written and used by the code | No outside person has read them; an AI-assisted pre-review fixed five findings and is **not** a review | One outside reader; the independent review (Q62) |
| P4 | Crosswalks to the OECD framework, Science policy columns and Externado instruments (Patch 11) | Mappings with an id check | The OECD field list still needs checking against the paper; unreviewed; ISO/IEC 25870: nothing mapped (the standard is unpublished) | A reviewer; the OECD paper |
| P5 | Case lifecycle (Patch 12) | State machine, a ledger event for every step, a drift report against the intake tool's counts | The transition table is a draft; the intake files were never loaded into a running GlobaLeaks | Kamanau (Q28 to Q32); a running intake instance |
| P6 | Promotion gate (Patch 13) | A form with no free text, a risk checklist, an override with a second approver, an audit | The severity table, the small-count threshold *k* and the quasi-identifiers are placeholders; roles are labels, so a second person is recorded, not proven | Kamanau (Q33 to Q38); the independent review |
| P7 | Evidence receipts and ledger anchoring (Patch 14) | Hash, request, verify; anchors that catch entries cut off the end | Nancy sends nothing (a person or a job does); no non-technical reader has tried the guide; how a court weighs a receipt is open | A lawyer (Q10, Q39 to Q41); a plain-language reader (Q42) |
| P8 | Clause tagging (Patch 15) | A person runs a model, Nancy checks each quoted passage, a person decides each tag | No gold set, no accuracy numbers, no products tagged; Spanish definitions unread | The terms collection (N2); a native reader |
| P9 | Claims-diff feed (Patch 16) | English and Spanish Atom feeds, a static site, a correction policy | No real entry; nothing hosted | The terms collection (N2) and P8; lawyers (Q44, Q45) |
| P10 | Chile regime map (Patch 17) | 27 rows (8 instruments, 9 events, 10 coverage), a validator, a marked draft | **0 of 27 rows reviewed by a lawyer, so nothing is published**; the neurorights bill's status is not verified on the Chamber's site; several primary texts not read | Kamanau's lawyers (Q47 to Q52) |
| P11 | Aggregates (Patch 18) | Counts per term with small cells and "subtraction" cells withheld; a refusal of a release that would undo an earlier one; a report template, English and Spanish | *k* is a placeholder, so every release is a DRAFT; nobody has tried to re-identify a record; with few records almost nothing is published | Kamanau (Q53 to Q58); an outside tester (Q54) |
| P12 | OECD export of public cases (Patch 19) | A tool where a person writes what is missing and approves each record | The shipped sheets are blank, so no real case exports; the field list is from a secondary source; no submission route confirmed; nobody contacted | Kamanau (Q59 to Q61); the OECD |
| P13 | Operations manual, disclosure policy, user guides, release bundle, handover plan (Patch 20) | Drafts, in English and Spanish where stated | The independent review is not commissioned; no host staff member has run anything; private vulnerability reporting is not confirmed; the Spanish has had no native reader | Host organisation (Q62 to Q68) |

A note on order: Patches 12, 15 and 16 list Patches 08 and 09 as dependencies, and were built
before them. That is why P8 and P9 have no real input yet. It is the main reason N1 and N2 come
first in the plan.

## 3. Not started

| # | What | What exists today | Planning estimate |
|---|---|---|---|
| N1 | **Deletion-evidence protocol** (Patch 08): a record of a deletion order, a company's attestation, challenge tests and the deadline clock | The [guide](patches/PATCH-08-deletion-evidence.md) only. No schemas, no code, no `nancy deletion` command; demo step 7 is skipped | 1.5 days, plus up to 3.25 hours of add-ons |
| N2 | **Terms collection** (Patch 09): a running Open Terms Archive collection for a few neurotech and biometric products | The [guide](patches/PATCH-09-terms-collection.md) only. `terms/` holds only `.gitkeep`; no collection repositories | 1.5 days |
| N3 | ISO/IEC 25870 mapping and export | Nothing. The standard is unpublished | Not sized |
| N4 | The reporter withdrawal token | Designed in the [data-protection design](security/data-protection-design.md), section 6. Not built | Not sized |
| N5 | A running intake instance (GlobaLeaks) loaded with the synthetic files, with threat-model assumptions AS1 and AS2 checked on it | Synthetic files in `deploy/globaleaks/`; never loaded | Not sized; needs a host |
| N6 | The independent security review | A [brief](security/independent-review.md) and an empty register. Not commissioned | Not sized; needs money and a reviewer (Q62) |
| N7 | Host agreement and host training: a signed agreement, two trained people, a clean-machine demo run by host staff | The [handover plan](handover.md) with empty tables. **No agreement with Kamanau is recorded in this repo** | Not sized |
| N8 | A release: tag, archive, DOI | [Release procedure](release.md) and `scripts/make-release.sh` exist; nothing tagged or archived | Not sized |
| N9 | Any intake of real reports | Deliberately blocked until the "Before any real data" list is done. None of it is done today | Not before the review and the lawyers' answers |

The planning estimates come from the patch guides. They are estimates, not logged hours.

## 4. How big is the work so far

Size is not value, and these numbers do not say the work is good. They say how much exists and how
much of it is tested. Every number and its command is in [`loi/evidence.md`](loi/evidence.md),
section 1.

| Measure | Value |
|---|---|
| Period of commits | 2026-11-30 to 2026-12-05 (23 commits) |
| Rust source | 29,858 lines in 78 files |
| Rust tests | 15,039 lines in 30 files; 785 tests, 0 failed |
| Taxonomy | 10 axes, 66 terms, 152 English and 152 Spanish text fields |
| Public cases | 3 cases, 7 sources |
| Ledger checking | 2 independent verifiers; 14,039 damaged copies, 0 disagreements |
| Documentation | 99 pages, 16 decision records (ADRs), 17 red lines, 21 patch guides (00 to 20) |

By the patch guides' own planning estimates, the patches that are built add up to about
**47.5 working days** of planned effort (Patches 00 to 07 and 10 to 19), and the two that are not
built (08 and 09) add up to **3 days**. Patch 20 is "ongoing until the end of the fellowship". These
are planning figures from the guides, not tracked time. Commit dates are the better record of when
work happened. The working agreements ([`03-working-agreements.md`](03-working-agreements.md))
say how AI assistance is used and recorded in this repo.

## 5. Fellowship plan (proposed)

**Assumptions.** The repo calls the second track the "fellowship-year track", so the plan uses four
quarters. If the real term differs, move the quarters; the order matters more than the dates.
Most of quarters 2 to 4 need answers from the host's lawyers. If they are slow, items 2, 3 and 4 of
quarter 1 can still go ahead, because they need nobody else's answer.

**Gates that do not move.**
1. No real data of any kind until every item in [Before any real data](operations/README.md#before-any-real-data) is done and dated.
2. The regime map and the claims-diff feed publish nothing a lawyer has not reviewed.
3. A placeholder (*k*, the severity table, the quasi-identifiers) changes only by a written decision record.
4. Anything the project cannot show is written in the README as a limit, not left out.

### Quarter 1: agree, and finish what the first phase left out

| # | Work | Done when |
|---|---|---|
| 1 | Host agreement and scope with Kamanau (Q1 to Q4, Q13, Q16) | A written agreement exists; scope is recorded as a decision record; permission to use the three cases is on file |
| 2 | **Patch 08, deletion-evidence protocol v0**: two schemas, validator, signing, deadline clock, `nancy deletion` commands, synthetic examples (complete, incomplete, forged), a plain-language protocol that says what it does not prove | `NANCY_DEMO_STRICT=1 make demo` passes with 12 of 12 steps |
| 3 | **Patch 09, terms collection**: 3 to 5 products (the guide names Emotiv, Interaxon/Muse, Roblox, Persona), public pages only | The collection repositories exist and the number of declaration files and version commits is recorded in `loi/evidence.md` |
| 4 | Fix the facts that are still loose: hash and archive link for the 7 case sources; the Worldcoin court-case identifier; the neurorights bill's committee report | 7 of 7 sources have a hash or archive link; the facts register is updated |
| 5 | Settle the taxonomy design questions (Q23 to Q27) and start the Spanish review | Taxonomy v0.2.0 is released; the Spanish review log shows terms reviewed |

### Quarter 2: get outside readers

| # | Work | Done when |
|---|---|---|
| 6 | Commission the independent security review and fix its high findings (Q62) | A review report is received; each high finding is fixed or answered in the review log |
| 7 | Lawyers review the regime map (Q46 to Q52) | The number of reviewed rows out of 27 is published; only reviewed rows are published |
| 8 | Set *k*, the severity table and the quasi-identifiers with Kamanau (Q35, Q53); an outside person tries to re-identify records (Q54) | Each decision is a decision record; the test result is written up, including failures |
| 9 | Native Spanish review of the taxonomy and the guides; a non-technical reader tries the receipts guide (Q14, Q42, Q68) | The review logs show who read what, by role |
| 10 | Kamanau signs off the lifecycle and the promotion gate (Q28 to Q34) | The draft banners come off, or the tables change |

### Quarter 3: run it on synthetic data, with host staff

| # | Work | Done when |
|---|---|---|
| 11 | Stand up the intake tool with the host; load the synthetic files; check assumptions AS1 and AS2 (Q5, Q6) | The drift report runs against a real instance's counts; the two assumptions are marked checked or corrected |
| 12 | Operations drills: two custodians, the escrow copy opens a record, a restore drill, a key rotation; **a host staff member runs the whole demo from the docs alone** | `DRILL PASSED` recorded; the clean-machine run is in [`handover.md`](handover.md) and every question asked has produced a fix to the docs |
| 13 | Scale the terms collection; build a gold set for clause tagging and report its accuracy; publish the first reviewed claims-diff entries under the correction policy (Q44, Q45) | Accuracy numbers (including bad ones) are in [`tagging-evaluation.md`](tagging-evaluation.md); at least one entry is reviewed and published, or a written reason it was not |
| 14 | Choose a time-stamp authority and who keeps the off-site copy of anchors (Q40) | An anchoring job runs on a schedule on synthetic data |

### Quarter 4: release and hand over

| # | Work | Done when |
|---|---|---|
| 15 | Confirm an OECD submission route; decide which cases count as AI incidents (Q59 to Q61) | The contact log shows who was asked and what they said; the first export record exists only if a lawyer approved it |
| 16 | Real data **only if** gate 1 is met | Either the checklist is complete and dated, or the final report says plainly that the project stayed on synthetic data |
| 17 | Tag, archive and give the release a DOI (Q65); train two host people; sign the maintenance agreement (Q67) | The release is archived; both people passed the sessions in [`handover.md`](handover.md); the agreement is signed |
| 18 | A final report of what worked, what did not and what is left | Every row of sections 1 to 3 has an updated label |

### How the plan can be checked

Each "Done when" is something a stranger can look at: a command that passes, a file that exists, a
number in `loi/evidence.md`, or a log that names a role and a date. If a row cannot be shown that
way at the end, the final report says so.

### Where a quarter 1 slip would hurt

Items 2 and 3 matter most. The protocol in item 2 is the part of the project that answers the
question the project exists for: whether a deletion order was carried out and who checked. Item 3
is the only part that works on real, public data and carries no reporter risk. Item 13 (clause
tagging and the claims-diff feed) cannot show real results without it.
