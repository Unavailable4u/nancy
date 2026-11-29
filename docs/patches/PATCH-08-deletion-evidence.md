# PATCH 08: Deletion-evidence protocol v0

**Track:** LOI (schema and validator), Year (tooling) · **Estimate:** 1.5 days · **Depends on:** 03, 06 · **Branch:** `patch/08-deletion`

## Goal
A machine-readable way to record a deletion order, a company's attestation, challenge tests and the deadline clock, so claims of deletion become falsifiable and time-bound.

## Why it matters
Courts are being asked to order certified deletion (the Roblox petition), and a past deletion order (Emotiv) has no public verification. Nancy cannot prove that data is gone. It can make unproven claims, silence and missed deadlines visible, and keep a tamper-evident record.

## What this protocol does **not** prove
Absence of data in a company's systems, backups, processors or trained models. It records what was ordered, what was claimed, who signed it, what was checked and what was not. Write this into the docs and never imply more.

## Fixed decisions
- `deletion_order` and `deletion_attestation` are JSON Schemas under `schemas/`.
- Signatures: Ed25519 over the canonical JSON (same canonical form as the ledger).
- Scope is explicit and itemised: data categories, systems, processors and subprocessors, backups, derived artefacts (models, embeddings, analytics), and what happened to each.
- Outcome states: `no_response`, `attestation_incomplete`, `attestation_received`, `challenge_passed`, `challenge_failed`, `disputed`.
- Never describe an attestation as verification.

## Steps
1. Write `schemas/deletion_order.schema.json`: `order_id`, `case_id`, `issued_by` (court or body, as a role), `issued_at`, `deadline`, `data_subject_ref` (opaque), `scope` (`data_categories[]`, `systems[]`, `processors[]` with name and role, `backups` {included, max_retention_days}, `derived_artifacts[]` with type and required handling), `standard_referenced` (free text, for example the petition's ISO wording, marked as framing), `source` (citation).
2. Write `schemas/deletion_attestation.schema.json`: `attestation_id`, `order_id`, `attested_at`, `signatory` {name, role, organisation}, `statements[]` (one per scope item: `item`, `action` in `deleted|retained_with_justification|not_applicable|retrained|anonymised`, `date`, `method`, `evidence_refs[]`), `retained_data_justification`, `signature` {alg: "ed25519", public_key, value}.
3. Implement `src/deletion/{mod,models,validate,sign,clock}.rs`:
   - `validate_order`, `validate_attestation` (schema plus checks that every order scope item has a statement).
   - `sign_attestation` and `verify_attestation` using the `ed25519-dalek` crate. Record the signer key fingerprint (SHA-256 of the public key).
   - `clock.status(order, ledger_events, now)` returns one of the outcome states and the days left or overdue.
4. Challenge tests are **recorded**, not automated: a `challenge` object with `type` in `access_request_after_deletion`, `processor_confirmation`, `account_status_check`, `other_lawful_check`, plus date, who ran it, result and notes. All checks must use lawful channels (formal requests, public interfaces). Never design or document anything that accesses a company's systems without permission.
5. CLI group `nancy deletion`: `validate-order FILE`, `validate-attestation FILE`, `sign FILE --key KEY`, `verify FILE`, `clock ORDER --ledger PATH`.
6. Synthetic examples under `examples/deletion/`: a complete order, a complete attestation, an incomplete one (missing the processor statement), a forged one (signature mismatch). Add a test per example.
7. Ledger integration: events `order_issued`, `attestation_received`, `challenge_run` carry the SHA-256 of the canonical document as commitment, so the documents are bound to the chain without being stored in it.
8. Write `docs/protocol/deletion-evidence.md` describing the protocol in plain language (Spanish version later), including the "does not prove" section and the questions for Kamanau's lawyers (open questions 8 and 9).
9. Optional if time: list which ISO or similar standards people cite for deletion practices, and mark each "reference only, not evidence of deletion". Check whether a PII-deletion guideline exists in the ISO/IEC 27555 line; record what you find in the facts register.

## Deliverables
Two schemas, validators, signing and verification, clock, synthetic examples, protocol doc, tests, CLI.

## Acceptance checklist
- [ ] An attestation missing a scope item fails validation
- [ ] A tampered or forged attestation fails signature verification
- [ ] The clock reports the right state for on-time, overdue and no-response cases
- [ ] The protocol doc contains an explicit "does not prove" section
- [ ] No automated action touches an external system

## Tests to write
Each example file; signature round trip; clock edge cases (deadline day, timezone handling in UTC); scope coverage check.

## Commit and PR
`feat(deletion): order and attestation schemas, signing and clock`.

## Pitfalls
- Words matter: "verified deletion" is a claim you cannot support. Use "attested" and "challenged".
- Treating ISO 27001 as proof of deletion. Record it as a standard the petition cites.
- Forgetting derived artefacts. Science found at least two companies trained models on user data.

## If you are stuck
Paste the schema and a failing example, or describe the scenario you cannot model.
