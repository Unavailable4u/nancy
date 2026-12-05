# PATCH 21: Status and fellowship plan

**Track:** Docs · **Estimate:** under 1 day · **Depends on:** 00 to 20 · **Branch:** `patch/21-status`

## Goal
One place that says, for every part of Nancy, whether it is done, partly done or not started, what the unfinished parts wait on, and what is planned for the fellowship, so that a reader who has never seen the project can judge the work done and the work left.

## What this patch changes
Documentation only. No code, schema, test or demo is changed.

- New: [`../STATUS.md`](../STATUS.md), with a section for each of done, partly done and not started, the size of the work, and a proposed plan in four quarters. Each plan item has a "done when" that a stranger can check.
- README: a "Status at a glance" section; the rows for Patches 08, 09 and 10 now say what is true.
- [`../loi/evidence.md`](../loi/evidence.md): every number re-run on 2026-12-06; new section for the size of the work; the strict-demo instruction corrected (see below).
- [`INDEX.md`](INDEX.md): a Status column.
- Patches 08 and 09: a status banner. The guides are unchanged.
- [`../04-schedule-to-LOI.md`](../04-schedule-to-LOI.md) and [`../00-START-HERE.md`](../00-START-HERE.md): a dated note and a link.

## Decision recorded
Patches 08 and 09 were on the LOI track. They are not built, and the rest of the project went ahead of them. They are moved to quarter 1 of the fellowship plan rather than rushed. The demo keeps skipping step 7 and says so. `NANCY_DEMO_STRICT=1 make demo` fails until Patch 08 is built; that is intended.

## Acceptance checklist
- [ ] `bash scripts/claims-lint.sh` and `bash scripts/check-no-forbidden-files.sh` pass
- [ ] Every number in STATUS.md and in the README status section appears in `loi/evidence.md` with its command
- [ ] The counts in STATUS.md (7, 13, 9) match the rows in its three tables
- [ ] Re-run the commands in `loi/evidence.md` after the last change, and update the values and the commit hash
- [ ] A reader from outside the project can say, after reading STATUS.md, what is finished and what is not

## AI assistance
This patch was drafted with an AI assistant, from the repository as it stood at commit `42752cf`. The author must read it and correct anything that is wrong before merging. It contains no application text.

## Commit and PR
`docs: status of every part and the fellowship plan (Patch 21)`.
