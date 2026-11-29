# PATCH 12: Case lifecycle

**Track:** Year (needs Kamanau input) · **Estimate:** 3 days · **Depends on:** 05, 06, 08 · **Branch:** `patch/12-lifecycle`

## Goal
Configure GlobaLeaks submission statuses for the internal steps, and record the external steps (regulator response, order, attestation, challenge) in the ledger.

## Fixed decisions
- Internal statuses live in GlobaLeaks; external steps live in the Nancy ledger. Do not duplicate state in two places without a reconciliation rule.
- Status names come from the taxonomy's `remedy_status` where possible.

## Steps
1. From Patch 01 notes, list how GlobaLeaks stores status changes and whether they are logged per case.
2. Agree the lifecycle with Kamanau: reported, triaged, legal route chosen, request sent, response, order, attestation, challenge, closed. Record as ADR.
3. Configure statuses and sub-statuses in a test GlobaLeaks instance; export the configuration to a file in `deploy/globaleaks/` (synthetic).
4. Write a small state machine in `src/lifecycle/` with allowed transitions (model states as an `enum` and transitions as a function returning `Result`, so illegal moves are rejected at one choke point). Test every allowed and several illegal transitions.
5. Each transition appends a ledger event (Patch 06). The commitment covers the transition record, not any report content.
6. Add a consistency report: ledger state versus GlobaLeaks status export, flagging drift.

## Acceptance checklist
- [ ] State machine rejects illegal transitions
- [ ] Every transition has a ledger event
- [ ] Drift report works on a synthetic case
- [ ] Lifecycle ADR signed off by Kamanau

## Pitfalls
Letting the tool's UI become the source of truth for external steps it cannot see.
