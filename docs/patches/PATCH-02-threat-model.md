# PATCH 02: Threat model and data-protection design

**Track:** LOI · **Estimate:** 2 days · **Depends on:** 01 · **Branch:** `patch/02-threat-model`

## Goal
Three documents a reviewer can read in ten minutes: threat model, data-protection design, red lines.

## Why it matters
For a tool near sensitive cases, this is the first thing a reviewer or a lawyer checks. It also settles what the code must never do.

## Fixed decisions
- Nancy stores commitments and metadata, never reports, identities or evidence.
- Identity separation stays in the intake tool.
- Aggregates are published only above a threshold decided in Patch 18.

## Steps
1. Copy `docs/security/threat-model-outline.md` to `threat-model.md` and fill every section. Use the three proposed reporter groups from `docs/security/README.md`, adjusting after Kamanau input.
2. Draw the data flow from `docs/02-architecture.md` and mark each trust boundary.
3. For each threat, write the mitigation and **the test or review that proves it**. If a mitigation has no check, mark it "policy only".
4. Write `data-protection-design.md` with one table row per stored item:
   | Item | Purpose | Class | Where | Retention | How destroyed | Who can read |
   Include ledger entries, key store records, public cases, terms snapshots, logs, backups.
5. Cover dynamic identifiability: write rules for small counts and rare cases (single litigant, small employer, small age group).
6. Cover legal compulsion honestly: what we hold, what we could be forced to produce, what we cannot produce because it is cryptographically destroyed (pending legal view, see open questions 7 and 9).
7. Finalise `red-lines.md`; each line gets an enforcement note (test, review, or policy).
8. Add a "what we do not claim" section: no claim of anonymity beyond the intake tool's, no claim that deletion is proven.
9. Ask one person outside the project (a security-minded friend, or Kamanau's technical contact) to read and comment. Record comments and responses in a short changelog.
10. Set `SECURITY.md` contact if not done.

## Deliverables
`docs/security/threat-model.md`, `data-protection-design.md`, `red-lines.md` (final), reviewer comments log.

## Acceptance checklist
- [ ] Every threat has mitigation, residual risk and an enforcement step
- [ ] Data-protection table covers every stored item
- [ ] Small-count and rare-case rules written
- [ ] Legal compulsion section written with open legal questions marked
- [ ] One external reader commented
- [ ] Nothing in the docs mentions a real private person

## Commit and PR
`docs: threat model, data-protection design and red lines`.

## Pitfalls
- Do not write the document as marketing. Name real weaknesses.
- Avoid inventing legal conclusions. Mark them as questions.

## If you are stuck
Paste your draft section and ask for adversarial review ("what would a company's lawyer try?").
