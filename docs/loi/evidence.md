<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# LOI evidence

This file holds facts and pointers for the Letter of Intent. It holds **no draft answers**: the
LOI text must be written by the project owner (see the AI rule in
[`../03-working-agreements.md`](../03-working-agreements.md)).

Rules for this file:

1. A number appears here only with the command that produced it and the value it printed.
2. If a number cannot be reproduced, it is not cited anywhere. A blank below means "not measured
   yet", not "zero".
3. Re-run every command after the last change and before the `loi-2026-12` tag, update the
   values, and fill the blanks in section 1.

## 0. Where these numbers come from

| | |
|---|---|
| First recorded | 2026-12-01, on top of commit `8d534eb` plus the Patch 10 changes |
| Re-recorded for the tag | _fill in: date, commit hash_ |
| Machine | Ubuntu 24.04, 1 CPU, Rust 1.89.0 from the distribution package (the repo asks for rustup stable; both are 1.89 or newer) |
| Run from | the repository root, after `cargo build --locked` |

## 1. Metrics

Commands assume the repository root and `nancy` built at `target/debug/nancy`
(`alias nancy=./target/debug/nancy`, or use `cargo run --locked --quiet --`).

### Taxonomy

| Metric | Value | Command |
|---|---|---|
| Axes and terms | 10 axes, 66 terms | `nancy taxonomy validate` (first line) |
| Taxonomy version | 0.1.0 | `cat taxonomy/v0/VERSION` |
| Languages | 2 (English, Spanish); 152 English and 152 Spanish text fields, so every label and definition has both | `grep -rhoE '^ *(en\|es):' taxonomy/v0/axes \| sed 's/ //g' \| sort \| uniq -c` |
| Terms still `draft` | 66 of 66 | `grep -rhE '^    status:' taxonomy/v0/axes \| sort \| uniq -c` |
| Spanish review done | 0 of 66 terms (66 pending) | `nancy taxonomy validate` (second line) |
| Open Spanish legal-term markers | 7 | `nancy taxonomy validate` (second line) |

### Public cases

| Metric | Value | Command |
|---|---|---|
| Cases coded | 3 | `nancy cases summary` (summary line) |
| Source entries cited | 7 (3 + 2 + 2, one list per case) | `nancy cases summary` (summary line) |
| Cases flagged "limited public information" | 2 of 3 | `nancy cases summary` (summary line) |
| Validator notes | 10 (most are: sources without a recorded `sha256` or `archive_url`; none of the 7 has either yet) | `nancy cases validate \| grep -c '^note:'` |

### Tests and CI

| Metric | Value | Command |
|---|---|---|
| Tests passing | 353, 0 failed | `cargo test --locked 2>&1 \| awk '/^test result/ {s+=$4} END {print s}'` |
| Test binaries | 14 (library, binary, 12 integration files) | `cargo test --locked 2>&1 \| grep -c 'Running'` |
| CI status on `main` at the tag | _not recorded yet: fill from the Actions page_ | `gh run list --workflow ci --branch main --limit 1` or <https://github.com/Unavailable4u/nancy/actions> |
| Guard checks | `claims-lint` and forbidden-files check pass | `bash scripts/claims-lint.sh && bash scripts/check-no-forbidden-files.sh` |
| `cargo deny` | _not run for this record_ | `cargo deny check` |

### Ledger and tamper detection

| Metric | Value | Command |
|---|---|---|
| Verifier tests whose name says a defect is detected | 24 (of 35 in `tests/ledger_verify.rs`) | `cargo test --locked --test ledger_verify -- --list 2>/dev/null \| grep -c detected` |
| Damaged ledger copies checked by both verifiers (Rust and the independent Python one) | 14039 copies, 0 disagreements | `python3 scripts/differential_check.py` |
| Kinds of tampering the demo shows detected | 3 (a changed, a deleted and a reordered entry); and 1 documented limit (truncation passes `verify` and shows only against an anchored head) | `bash examples/ledger_demo.sh` |
| Shred tests | 42 (13 CLI, 23 lifecycle, 6 property) | `cargo test --locked --test shred_cli --test shred_lifecycle --test shred_props` |

### Demo

| Metric | Value | Command |
|---|---|---|
| `make demo` from a fresh clone, build included, crates already in the cargo cache | 53 s (limit: 120 s) | `git clone <repo> fresh && cd fresh && time make demo` |
| The demo script alone | 0 to 1 s (the script enforces a 120 s budget itself) | `NANCY=./target/debug/nancy bash examples/demo_all.sh` |
| Steps that ran | 6 of 7; step 7 (deletion evidence) skipped because Patch 08 is not merged | same |
| Re-run strictly, with nothing skipped | _blank until Patch 08 merges_ | `NANCY_DEMO_STRICT=1 make demo` |

The 53 s includes compiling the crate, on one CPU, with dependencies already downloaded. A first
run on a fresh machine also downloads crates and installs the toolchain, so measure it there
before saying "under two minutes" anywhere.

### Not available yet: do not cite

| Metric | Why | What to record when it exists |
|---|---|---|
| Products tracked and versions captured in the terms collection | Patch 09 is not merged; `terms/` holds only `.gitkeep` and no collection repos exist | Command and output from the collection repos, for example the number of declaration files and the number of version commits |
| Deletion-evidence examples validated and rejected | Patch 08 is not merged; there is no `nancy deletion` command | The `NANCY_DEMO_STRICT=1` demo output, step 7 |

## 2. Evidence map

For each form field: the artefacts you can point to, and the question the patch guide says you
answer in your own words. Close this file and write the answers yourself.

| Form field | Artefacts to point to | Question you answer yourself |
|---|---|---|
| Proposed Project Title | Project name Nancy; [`../../README.md`](../../README.md) | Does the title say what it does? |
| Project Summary (200 words) | [`../01-project-brief.md`](../01-project-brief.md) (planning notes, not LOI text); [`../../README.md`](../../README.md); section 1 above | What exists, what is next, what changes for whom? |
| One-liner | `make demo` output ([`../../README.md`](../../README.md#quick-start-ubuntu)) | What makes it interesting to a stranger? |
| Target Users | Reporter groups, marked "confirm with Kamanau": [`../security/README.md`](../security/README.md#proposed-reporter-groups-confirm-with-kamanau); [`../open-questions-for-kamanau.md`](../open-questions-for-kamanau.md) questions 1 to 4 | Who specifically, and how do you know they need it? |
| Traction to Date | Section 1 above; section 3 below (what is not true yet) | Which numbers are real and measurable today? |
| Primary Output(s) | Tool: `src/`, `examples/`. Dataset: [`../../cases/public/`](../../cases/public/README.md), [`../../taxonomy/v0/`](../../taxonomy/v0/CHANGELOG.md). Policy framework: [`../security/`](../security/README.md) | Which of tool, dataset, policy framework apply? |
| Project Stage | [`../patches/INDEX.md`](../patches/INDEX.md); [`../04-schedule-to-LOI.md`](../04-schedule-to-LOI.md); status table in the README | Honestly, which stage? |
| Project Impact | "The gap" in [`../01-project-brief.md`](../01-project-brief.md#the-gap-as-researched); [`../research/verified-facts.md`](../research/verified-facts.md) | What changes in the field if it works? |
| Disruption | [`../01-project-brief.md`](../01-project-brief.md) | Who would be most disrupted, and why? |
| Project Milestones | [`../04-schedule-to-LOI.md`](../04-schedule-to-LOI.md); [`../patches/INDEX.md`](../patches/INDEX.md) (Patches 11 to 20) | What is a realistic quarterly timeline, subject to host revision? |
| Charitable purpose, public benefit | [`../01-project-brief.md`](../01-project-brief.md); [`../decisions/ADR-0001-licensing.md`](../decisions/ADR-0001-licensing.md) | Who benefits beyond direct users? |
| Working in the open | Code [`../../LICENSE`](../../LICENSE) (AGPL-3.0-or-later); content [`../../LICENSE-CONTENT`](../../LICENSE-CONTENT) (CC BY 4.0); public repo; [`../research/third-party-licenses.md`](../research/third-party-licenses.md); public case dataset | Which boxes honestly apply? |
| Track I host organisation (Kamanau) | [`../open-questions-for-kamanau.md`](../open-questions-for-kamanau.md) question 16 | Will you name Kamanau, and has Kamanau agreed? |

## 3. What is not true yet: do not claim

Each line is a fact from the repository today. Update it when it changes.

- **No deployment, no users, no real reporters.** Everything runs on synthetic data and public
  records. Pre-launch is fine; say so.
- **No external review.** Nobody outside the project has read the threat model
  ([`../security/review-log.md`](../security/review-log.md)).
- **The Spanish taxonomy is unreviewed.** 0 of 66 terms are signed off; seven legal-term markers
  are open.
- **The deletion-evidence protocol and the terms collection are not built** (Patches 08 and 09).
- **The ledger shows tampering, not authorship, time, or truncation** unless a head was anchored
  elsewhere ([`../security/ledger-guarantees.md`](../security/ledger-guarantees.md)). Version 1
  has no signatures.
- **Crypto-shredding is not legal deletion**, and nothing here says what a court would accept
  ([`../security/shredding-limits.md`](../security/shredding-limits.md)).
- **The case sources have no recorded hash or archive link yet** (0 of 7), and two of the three
  cases carry "limited public information".
- **Open decisions for Kamanau:** 27 questions are unanswered
  (`grep -cE '^[0-9]+\. ' docs/open-questions-for-kamanau.md`), including whether the scope is
  neural data only or mental and biometric privacy.
- **No Kamanau agreement is recorded in this repo.**

## 4. Your steps (no code)

These are in the patch guide, not done by this patch:

- [ ] **Write the LOI answers yourself**, from the evidence above.
- [ ] **Peer read:** one person outside the project reads your draft and says what they think the
      project does. If it differs from what you meant, fix the writing.
- [ ] **Check against the form:** word limits (the Project Summary is capped at 200 words),
      required fields, which output and open-work boxes you tick, whether you name Kamanau.
- [ ] **Before the tag:** run `make check`, then `NANCY_DEMO_STRICT=1 make demo`; paste that
      output into the README transcript; re-run every command in section 1; fill the blanks.
- [ ] **Freeze:** after the last green CI run on `main`:
      `git tag -a loi-2026-12 -m "LOI evidence freeze" && git push origin loi-2026-12`.
      No features after the tag.
