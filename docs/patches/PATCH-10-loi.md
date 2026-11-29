# PATCH 10: LOI assembly

**Track:** LOI · **Estimate:** 2 days (including your writing time) · **Depends on:** 00 to 09 · **Branch:** `patch/10-loi`

## Goal
A reproducible demo, honest metrics, and the evidence you will point to when you write the LOI **yourself**.

## The rule
The text of the LOI must be your own work. This patch prepares evidence and structure. It does not contain draft answers, and your AI assistant must not write them. You can ask it to check clarity, find gaps or play a sceptical reviewer after you have written.

## Steps
1. **One-command demo.** Write `examples/demo_all.sh` that, from a clean checkout and `make setup`, runs: taxonomy validation, case validation and summary, taxonomy build, ledger demo with tamper detection, shred demo, deletion-evidence example validation. It must finish in under two minutes and print a short, readable summary.
2. **README polish.** Top of the README: one sentence of purpose, a three-command quick start, a table of what exists now versus planned, and honest limits. Link the threat model.
3. **Metrics.** Collect real numbers only, and record the command that produced each in `docs/loi/evidence.md`:
   - taxonomy axes and terms, languages
   - public cases coded and sources cited
   - tests count and CI status
   - products tracked and versions captured in the terms collection
   - ledger tamper tests that pass
4. **Evidence map.** For each field of the form (below) list the repo artefact you can point to. Then close the laptop and write the answers yourself.
5. **Peer read.** Have one person from outside the project read your LOI draft and tell you what they think the project does. If it differs from what you meant, fix the writing.
6. **Check against the form.** Word limits (the Project Summary is capped at 200 words), required fields, which outputs and open-work boxes you will tick, and whether you will name a Track I host organisation (Kamanau).
7. **Freeze.** Tag the repo `loi-2026-12` after the last green CI run. Do not add features after the tag.

## Form fields and what to prepare (not drafted answers)

| Field | Evidence you can use | Question you answer in your own words |
|---|---|---|
| Proposed Project Title | Project name Nancy | Does the title say what it does? |
| Project Summary (200 words) | Brief, README | What exists, what is next, what changes for whom? |
| One-liner | Demo output | What makes it interesting to a stranger? |
| Target Users | Threat model's reporter groups | Who specifically, and how do you know they need it? |
| Traction to Date | Metrics file | Which numbers are real and measurable today? |
| Primary Output(s) | Repo layout | Which of tool, dataset, policy framework apply? |
| Project Stage | Roadmap | Honestly, which stage? |
| Project Impact | Gap analysis in the brief | What changes in the field if it works? |
| Disruption | Brief | Who would be most disrupted, and why? |
| Project Milestones | `docs/04-schedule` plus the patch list | What is a realistic quarterly timeline, subject to host revision? |
| Charitable purpose, public benefit | Brief, licence | Who benefits beyond direct users? |
| Working in the open | Licence, public repo, dataset | Which boxes honestly apply? |

## Deliverables
Demo script, polished README, metrics file with commands, evidence map, tag.

## Acceptance checklist
- [ ] `examples/demo_all.sh` runs clean on a fresh clone
- [ ] Every number you intend to cite is in `docs/loi/evidence.md` with its command
- [ ] A non-project reader described the project correctly after reading your draft
- [ ] LOI answers were written by you
- [ ] Repo tagged

## Commit and PR
`docs: LOI evidence and demo`.

## Pitfalls
- Citing a number you cannot reproduce.
- Claiming deployment or users you do not have. Pre-launch is fine; say so.
- Tuning the project description to match the form instead of describing the project.

## If you are stuck
Ask for a sceptical review of your written draft, or for a check that each claim in it has evidence.
