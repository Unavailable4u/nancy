<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# LOI evidence

This file holds facts and pointers for the Letter of Intent. It holds **no draft answers**: the
LOI text must be written by the project owner (see the AI rule in
[`../03-working-agreements.md`](../03-working-agreements.md)).

For a part-by-part account of what is done, partly done and not started, and the plan for the
fellowship, see [`../STATUS.md`](../STATUS.md).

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
| Re-recorded | 2026-12-06, on commit `42752cf` (before the Patch 21 documentation changes, which touch no code) |
| Re-recorded for the tag | _fill in: date, commit hash_ |
| Machine | A fresh Ubuntu 24.04 sandbox, Rust 1.89.0 from the Ubuntu package `rustc-1.89` (the repo asks for rustup stable; both are 1.89 or newer). `rustfmt`, `clippy` and `cargo-deny` were **not** available there, so `make check` was not run as a whole; see "Tests and CI" |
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
| Source entries cited | 7 | `nancy cases summary` (summary line) |
| Cases flagged "limited public information" | 2 of 3 | `nancy cases summary` (summary line) |
| Validator notes | 10 (most are: sources without a recorded `sha256` or `archive_url`; none of the 7 has either yet) | `nancy cases validate \| grep -c '^note:'` |

### Tests and CI

| Metric | Value | Command |
|---|---|---|
| Tests passing | 785, 0 failed | `cargo test --locked 2>&1 \| awk '/^test result/ {s+=$4} END {print s}'` |
| Test binaries | 31 (library, binary and integration test files) | `cargo test --locked 2>&1 \| grep -c 'Running'` |
| CI status on `main` at the tag | _not recorded yet: fill from the Actions page_ | `gh run list --workflow ci --branch main --limit 1` or <https://github.com/Unavailable4u/nancy/actions> |
| Guard checks | `claims-lint` and forbidden-files check pass | `bash scripts/claims-lint.sh && bash scripts/check-no-forbidden-files.sh` |
| `cargo fmt`, `clippy`, `cargo deny` | _not run for this record_ (tools not available on the recording machine) | `make check` |
| Crosswalk check and regime validation | both run and exit 0 | `nancy taxonomy crosswalk-check` and `nancy regime validate` |

### Ledger and tamper detection

| Metric | Value | Command |
|---|---|---|
| Verifier tests whose name says a defect is detected | 24 (of 35 in `tests/ledger_verify.rs`) | `cargo test --locked --test ledger_verify -- --list 2>/dev/null \| grep -c detected` and `... \| grep -c ': test'` |
| Damaged ledger copies checked by both verifiers (Rust and the independent Python one) | 14039 copies, 0 disagreements | `python3 scripts/differential_check.py` |
| Kinds of tampering the demo shows detected | 3 (a changed, a deleted and a reordered entry); and 1 documented limit (truncation passes `verify` and shows only against an anchored head) | `bash examples/ledger_demo.sh` |
| Shred tests | 43 (14 CLI, 23 lifecycle, 6 property) | `cargo test --locked --test shred_cli --test shred_lifecycle --test shred_props` |

### Demo

| Metric | Value | Command |
|---|---|---|
| Steps that ran | 11 of 12; step 7 (deletion evidence) skipped because Patch 08 is not built | `NANCY=./target/debug/nancy bash examples/demo_all.sh` |
| The demo script alone, after the build | 18 s (the script enforces a 120 s budget itself) | same |
| First `cargo build --locked` in a fresh sandbox, crates fetched in the same step | 73 s | `time cargo build --locked` |
| `make demo` from a fresh clone on a fresh machine | _not measured: do this on your own machine before saying "under two minutes" anywhere_ | `git clone <repo> fresh && cd fresh && time make demo` |
| Re-run strictly, with nothing skipped | _blank until Patch 08 is built; the strict run **fails on purpose** today_ | `NANCY_DEMO_STRICT=1 make demo` |

### Size of the work

Size is not value. These say how much exists, not how good it is. Planning estimates come from the
patch guides' `Estimate:` lines and are **not** tracked hours.

| Metric | Value | Command |
|---|---|---|
| Commits, and the period | 23 commits, 2026-11-30 to 2026-12-05 | `git rev-list --count HEAD`; `git log --reverse --format=%ad --date=short \| head -1`; `git log -1 --format=%ad --date=short` |
| Rust source | 29,858 lines in 78 files | `git ls-files 'src/*.rs' \| wc -l` and `git ls-files 'src/*.rs' \| xargs cat \| wc -l` |
| Rust tests | 15,039 lines in 30 files | `git ls-files 'tests/*.rs' \| wc -l` and `git ls-files 'tests/*.rs' \| xargs cat \| wc -l` |
| Python scripts | 2 files, 283 lines | `git ls-files 'scripts/*.py' \| xargs cat \| wc -l` |
| Documentation pages | 99 | `git ls-files 'docs/*.md' 'docs/**/*.md' \| sort -u \| wc -l` |
| Decision records (ADRs) | 16 | `git ls-files 'docs/decisions/ADR-*.md' \| wc -l` |
| Patch guides | 21 (before Patch 21) | `git ls-files 'docs/patches/PATCH-*.md' \| wc -l` |
| Red lines | 17 | `grep -cE '^## [0-9]+\.' docs/security/red-lines.md` |
| Open questions for the host | 68 | `grep -cE '^[0-9]+\. ' docs/open-questions-for-kamanau.md` |
| Planning estimate, patches built (00 to 07, 10 to 19) | about 47.5 working days | sum of the `Estimate:` lines: `grep -n "Estimate" docs/patches/PATCH-*.md` |
| Planning estimate, patches not built (08 and 09) | 3 working days, plus up to 3.25 hours of add-ons | same |

### Not available yet: do not cite

| Metric | Why | What to record when it exists |
|---|---|---|
| Products tracked and versions captured in the terms collection | Patch 09 is not started (moved to the fellowship plan, quarter 1); `terms/` holds only `.gitkeep` and no collection repos exist | Command and output from the collection repos, for example the number of declaration files and the number of version commits |
| Deletion-evidence examples validated and rejected | Patch 08 is not started (moved to the fellowship plan, quarter 1); there is no `nancy deletion` command | The `NANCY_DEMO_STRICT=1` demo output, step 7 |

## 2. Evidence map

For each form field: the artefacts you can point to, and the question the patch guide says you
answer in your own words. Close this file and write the answers yourself.

| Form field | Artefacts to point to | Question you answer yourself |
|---|---|---|
| Proposed Project Title | Project name Nancy; [`../../README.md`](../../README.md) | Does the title say what it does? |
| Project Summary (200 words) | [`../01-project-brief.md`](../01-project-brief.md) (planning notes, not LOI text); [`../../README.md`](../../README.md); [`../STATUS.md`](../STATUS.md); section 1 above | What exists, what is next, what changes for whom? |
| One-liner | `make demo` output ([`../../README.md`](../../README.md#quick-start-ubuntu)) | What makes it interesting to a stranger? |
| Target Users | Reporter groups, marked "confirm with Kamanau": [`../security/README.md`](../security/README.md#proposed-reporter-groups-confirm-with-kamanau); [`../open-questions-for-kamanau.md`](../open-questions-for-kamanau.md) questions 1 to 4 | Who specifically, and how do you know they need it? |
| Traction to Date | Section 1 above; section 3 below (what is not true yet); [`../STATUS.md`](../STATUS.md) sections 1 to 4 | Which numbers are real and measurable today? |
| Primary Output(s) | Tool: `src/`, `examples/`. Dataset: [`../../cases/public/`](../../cases/public/README.md), [`../../taxonomy/v0/`](../../taxonomy/v0/CHANGELOG.md). Policy framework: [`../security/`](../security/README.md) | Which of tool, dataset, policy framework apply? |
| Project Stage | [`../STATUS.md`](../STATUS.md); [`../patches/INDEX.md`](../patches/INDEX.md) (Status column); status table in the README | Honestly, which stage? |
| Project Impact | "The gap" in [`../01-project-brief.md`](../01-project-brief.md#the-gap-as-researched); [`../research/verified-facts.md`](../research/verified-facts.md) | What changes in the field if it works? |
| Disruption | [`../01-project-brief.md`](../01-project-brief.md) | Who would be most disrupted, and why? |
| Project Milestones | [`../STATUS.md`](../STATUS.md) section 5 (a proposal, four quarters, each item with a "done when"); [`../patches/INDEX.md`](../patches/INDEX.md) | What is a realistic quarterly timeline, subject to host revision? |
| Charitable purpose, public benefit | [`../01-project-brief.md`](../01-project-brief.md); [`../decisions/ADR-0001-licensing.md`](../decisions/ADR-0001-licensing.md) | Who benefits beyond direct users? |
| Working in the open | Code [`../../LICENSE`](../../LICENSE) (AGPL-3.0-or-later); content [`../../LICENSE-CONTENT`](../../LICENSE-CONTENT) (CC BY 4.0); public repo; [`../research/third-party-licenses.md`](../research/third-party-licenses.md); public case dataset | Which boxes honestly apply? |
| Track I host organisation (Kamanau) | [`../open-questions-for-kamanau.md`](../open-questions-for-kamanau.md) question 16 | Will you name Kamanau, and has Kamanau agreed? |

## 3. What is not true yet: do not claim

Each line is a fact from the repository today. Update it when it changes.

- **No deployment, no users, no real reporters.** Everything runs on synthetic data and public
  records. Pre-launch is fine; say so.
- **No external review.** Nobody outside the project has read the threat model
  ([`../security/review-log.md`](../security/review-log.md)). An AI-assisted pre-review is not a review.
- **Built is not reviewed.** Patches 11 to 20 exist as tooling and drafts. None has had an outside
  reader, a lawyer or a native Spanish reader. See [`../STATUS.md`](../STATUS.md), section 2.
- **The Spanish taxonomy is unreviewed.** 0 of 66 terms are signed off; seven legal-term markers
  are open.
- **The deletion-evidence protocol and the terms collection are not started** (Patches 08 and 09,
  moved to the fellowship plan, quarter 1).
- **The ledger shows tampering, not authorship, time, or truncation** unless a head was anchored
  elsewhere ([`../security/ledger-guarantees.md`](../security/ledger-guarantees.md)). Version 1
  has no signatures.
- **Crypto-shredding is not legal deletion**, and nothing here says what a court would accept
  ([`../security/shredding-limits.md`](../security/shredding-limits.md)).
- **The case sources have no recorded hash or archive link yet** (0 of 7), and two of the three
  cases carry "limited public information".
- **No lawyer has reviewed any row of the regime map** (0 of 27), so nothing is published.
- **Open decisions for Kamanau:** 68 questions are unanswered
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
- [ ] **Before the tag:** run `make check` on your own machine, then `make demo` and paste its
      output into the README transcript (it says `11 of 12 steps ran, 1 skipped`; that is true
      today, and the strict run `NANCY_DEMO_STRICT=1 make demo` is **expected to fail** until
      Patch 08 is built); re-run every command in section 1; fill the blanks, including the CI
      status.
- [ ] **Freeze:** after the last green CI run on `main`:
      `git tag -a loi-2026-12 -m "LOI evidence freeze" && git push origin loi-2026-12`.
      No features after the tag.
