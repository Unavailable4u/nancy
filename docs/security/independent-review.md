# Independent security review: brief and record

> **Status: not commissioned. No report has been received.** Patch 20's first acceptance box stays open until a report exists, from someone who qualifies below, and its high findings are fixed.

## Who qualifies
A person or firm who did not write Nancy, is not the maintainer or the maintainer's AI assistant, has no stake in the outcome, and has done security review of applications that use cryptography. A friendly reader's comments are welcome in the [review log](review-log.md) but are not this review.

## Commissioning (for whoever pays: open question 62)
1. Agree scope, time, fee, the severity scale below, a private channel, and what may be published and when.
2. Give the reviewer one commit or tag, written in the agreement.
3. Data rules: **synthetic data only.** No real report, key or case detail changes hands.
4. Agree a retest of fixed high findings.

## Scope

| Area | Where to look |
|---|---|
| Threat model and red lines | [`threat-model.md`](threat-model.md), [`red-lines.md`](red-lines.md), [`data-protection-design.md`](data-protection-design.md) |
| Ledger | `src/ledger/`, `scripts/verify_ledger.py`, [ADR-0003](../decisions/ADR-0003-ledger-format.md), [guarantees](ledger-guarantees.md) |
| Shredding and key rotation | `src/shred/` (**`rotate.rs` first: newest**), [ADR-0004](../decisions/ADR-0004-crypto-shredding.md), [ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md), [limits](shredding-limits.md) |
| Anchoring and receipts | `src/receipt/` (hand-written DER and OpenTimestamps parsers), `examples/anchor_job.sh`, [ADR-0010](../decisions/ADR-0010-evidence-receipts-and-anchoring.md) |
| Promotion tooling | `src/promotion/`, `src/lifecycle/`, [ADR-0009](../decisions/ADR-0009-promotion-gate.md) |
| Publication paths | `src/aggregate/` ([threat review](aggregate-threats.md)), `src/export/`, `src/claims/` |
| Deletion-evidence protocol | **Not built.** Only its design exists ([Patch 08 guide](../patches/PATCH-08-deletion-evidence.md)). A comment on the design is welcome; the code, when written, needs a further review |
| Operations | [`docs/operations/`](../operations/README.md), above all key custody and restore |
| Supply chain and CI | `Cargo.lock`, `deny.toml`, `.github/workflows/` |

Out of scope: GlobaLeaks itself, the hosting provider, legal conclusions.

## Starting points
```bash
make setup && make demo        # every synthetic demo
make check                     # needs: cargo install cargo-deny --locked
```
Read the [pre-review findings](pre-review-2026-12-05.md) **after** forming your own view, so they do not steer you.

## Questions we most want answered
1. As the company's lawyer: how would you argue that the ledger, or a shred record, proves nothing?
2. With the ledger, or the ledger and the intake tool's logs: how would you identify a reporter?
3. With write access to the host, but no KEK: what can you forge or destroy that no check shows?
4. With an old backup: what comes back?
5. Can `rotate-kek` lose keys, copy a shredded one, or leave key bytes somewhere?
6. Which claim in the documents is stronger than the code supports?
7. Is two full copies of the KEK with two custodians reasonable, or must this change before real data?
8. Which open observation in the pre-review would you rate higher?

## Severity

| Level | Meaning |
|---|---|
| Critical | A reporter can be identified, or protected content or keys read, without special access |
| High | The same with access a plausible attacker can get; or a check Nancy relies on can be made to pass when it should fail |
| Medium | Needs unusual conditions, or weakens a control that has another behind it |
| Low | Hardening; clarity |

**Acceptance:** every critical and high finding is fixed and retested, or the host decides in writing, with reasons, not to use the affected part.

## What the report should contain
Reviewer and independence statement · commit reviewed · dates · method and what was **not** covered · findings, each with severity, reproduction on synthetic data and advice · claims in the documents to weaken · retest result.

## Publication
Findings and fixes are published here once fixed, or once it is safe: the report as `docs/security/reviews/<year-month>-<reviewer>.md` or a linked file, with the reviewer's agreement. A detail that would help an attack on an unfixed fault is held back, and the row says that something is held back.

## Findings register

| ID | Date received | Severity | Summary (safe to publish) | Status | Fix (commit or decision) | Retested by, date |
|---|---|---|---|---|---|---|
| | | | _No independent findings yet._ | | | |
