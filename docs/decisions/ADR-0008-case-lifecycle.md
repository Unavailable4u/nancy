# ADR-0008: Case lifecycle, and how the ledger and the intake tool stay in step

- **Status:** proposed. **Not signed off.** The lifecycle table below is a draft for Kamanau to change; Patch 12's acceptance checklist needs their sign-off and this record does not have it.
- **Date:** 2026-12-02
- **Decided by:** maintainer, on review of the Patch 12 pull request, with Kamanau's lawyers for the lifecycle itself. Drafted with AI assistance (see the PR).

## Context
The [Patch 12 guide](../patches/PATCH-12-lifecycle.md) fixes two things: internal steps are statuses in GlobaLeaks, external steps (response, order, attestation, challenge) are ledger events, and nothing is duplicated in both places without a reconciliation rule. It lists the lifecycle as "reported, triaged, legal route chosen, request sent, response, order, attestation, challenge, closed" and leaves open which moves between them are allowed, and how to reconcile.

What GlobaLeaks keeps, read in its source on 2026-12-02 (`backend/globaleaks/models/__init__.py` and the admin handlers):
- A status has an `id`, a `label` per language, an `order` and a `tip_timetolive`. A sub-status has the same plus the id of its status. Both default `tip_timetolive` to 0.
- Every new tenant gets three built-in statuses with the plain ids `new`, `opened` and `closed`.
- A report (`internaltip`) holds only its **current** `status`, `substatus` and `update_date`. No table of per-report status changes was found. A generic `auditlog` table exists; **whether a status change is written to it was not checked**, because the handler file could not be fetched. Neither was the meaning of `tip_timetolive` values.

So the intake tool is a poor record of *when* a status changed, and it cannot show steps that happen outside it at all. That is why the ledger, not the tool, is the source of truth.

## Options considered
**Where external steps live**
- As GlobaLeaks statuses too. The tool's screen would look like the case file and would get edited like one; it cannot hold dates of changes, counterparties or what was sent (Patch 12 pitfall). Refused.
- In the ledger only. Chosen.

**Who is the source of truth where both hold a step**
- The intake tool. A status can be changed there by anyone with access, with no ledger entry. Refused.
- The ledger. Chosen. The tool's status is a convenience for the people working in it; a difference is *drift*, and a person looks at it.

**How to compare**
- Report by report. Needs a table that links each report to a case, which red line 9 and threat I4 forbid.
- Counts per status. Chosen. It cannot say *which* report is out of step, and two opposite mistakes cancel out; the report says so.

**Enforcing the rules**
- Check in the CLI before calling the ledger. Another writer can change the history between the check and the append.
- Check inside the ledger's exclusive lock, with the history that lock verified. Chosen (`append_committing_with_history`).

## Decision

### The lifecycle (draft)
Ten states, one per lifecycle event of ADR-0003. `closed` is final.

| From | May move to |
|---|---|
| (new case) | `reported` |
| `reported` | `triaged`, `closed` |
| `triaged` | `promoted`, `legal_route_chosen`, `closed` |
| `promoted` | `legal_route_chosen`, `closed` |
| `legal_route_chosen` | `request_sent`, `closed` |
| `request_sent` | `request_sent`, `response_received`, `order_issued`, `attestation_received`, `closed` |
| `response_received` | `response_received`, `request_sent`, `order_issued`, `attestation_received`, `closed` |
| `order_issued` | `order_issued`, `attestation_received`, `request_sent`, `closed` |
| `attestation_received` | `attestation_received`, `challenge_run`, `closed` |
| `challenge_run` | `challenge_run`, `attestation_received`, `request_sent`, `closed` |
| `closed` | nothing |

Steps that really repeat (a follow-up request, a second reply, an appeal court's order, a revised attestation, another check) may repeat. A challenge needs an attestation to challenge; nothing skips the route; a new matter gets a new case id.

`record_shredded` and the genesis entry are not steps. A shred concerns one stored record, can happen in any state, and never changes the state.

### How it is built
- `State` is an enum and `next(current, event)` is the only function that decides whether a step is allowed. The table is one `match` in `state.rs`; tests list every allowed pair separately.
- `record_transition` checks the step and appends its ledger event under the ledger's lock. The entry's commitment covers a **transition record**: `kind`, `v`, the case id, `from`, `to` and the taxonomy status. It holds no report content and no free text. A refused step writes nothing: not to the ledger, not to the key store, not to the payload store.
- `replay` reads the states back out of a ledger and applies the same function to every entry. `nancy ledger append` is the low-level tool and does not know the lifecycle, so replay reports entries the machine would refuse (`Violation`) and does not apply them.
- Status names come from the taxonomy's `remedy_status` where one term fits (`State::remedy_status`, checked against the taxonomy by a test): the four states before a request all map to `none_sought`. `challenge_run` has none, because the taxonomy splits it into `challenge_passed` and `challenge_failed` and the event does not say which.

### What the intake tool is configured with
Five statuses for the internal steps: Reported, Triaged, Legal route chosen, Request sent, and the built-in Closed, with four `Nancy: ...` sub-statuses so Nancy's own closures can be told from other closures. No status for external steps; `promoted` has none either, since a status change for it would put a second timestamp beside the ledger's (threat I3). A report in an external state shows as `Request sent` until the case closes.

### The reconciliation rule
For each of the five statuses, the number of reports the intake tool shows must equal the number of ledger cases expected there (`State::intake_status`). `nancy lifecycle drift` compares them, up to the moment the export was read (`as_of`), and exits 1 on a difference, on a missing status or sub-status in the tool, or on an entry in the ledger that breaks the lifecycle. The export holds counts and nothing else; a file with a field that could hold a report id, receipt, user or case id is refused, and no error message echoes a value from the file.

## Consequences
- Changing the lifecycle is one edit to `State::allowed_next` and one to the test table; the tests name the pairs that moved.
- The drift report cannot find *which* report is wrong, and equal counts do not show every report is in the right place. It also cannot see a change made and reverted between two exports.
- `role` is a label (ADR-0003). Nothing stops a role from taking a step it should not.
- Ledger times are the host's clock; the comparison with `as_of` inherits that.
- Reopening a closed case is not possible. The workaround is a new case, which loses the link between the two.

## Open points
For Kamanau:
1. **Is the table right?** Above all: may `closed` be left from any state, may `promoted` be skipped (Patch 13 may require it before a route is chosen), may a request follow an order, and may a case reopen.
2. **Who may take which step** (custodian, lawyer, system)? Not enforced today.
3. **What marks a case that went to court** (`litigation_filed`) and **a deadline that passed** (`no_response`)? Neither is an event. Today a filing is a `request_sent`, and a missed deadline is the Patch 08 clock, not a state.
4. **Challenge outcome.** `challenge_passed` and `challenge_failed` need the outcome in the challenge record (Patch 08), which is not built.
5. **Closing reasons** stay in the intake tool as sub-statuses. Is that acceptable, or should the ledger record one?

For whoever runs the intake tool:
6. **No GlobaLeaks instance was run.** The files in `deploy/globaleaks/` follow the field names in its source and were written by hand, not exported. Patch 12 step 3 (configure a test instance and export it) is still to do, together with checking that the tool accepts these statuses.
7. **`tip_timetolive`** decides how long a report is kept in a status. Its values were not verified, and the files say 0. Decide it with the data controller (open question 6) before the first real closure.
8. **Should `Reported` be the built-in `new`** rather than a status of its own? Not tested.
9. **Does a status change leave a per-report trace** in GlobaLeaks' audit log? Not checked. If it does, it is a second timeline to account for.
