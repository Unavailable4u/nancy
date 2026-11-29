# PATCH 13: Promotion gate

**Track:** Year (needs Kamanau and legal input) · **Estimate:** 5 days · **Depends on:** 02, 05, 06 · **Branch:** `patch/13-promotion`

## Goal
A human-reviewed step that converts a confidential report into a de-identified analytic record, with a re-identification risk checklist and a ledger entry.

## Why it matters
Reports in GlobaLeaks are encrypted to human recipients. Nancy cannot and should not read them. A person must decide what to promote. This gate makes that decision careful and auditable. It is also the riskiest feature in the project.

## Fixed decisions
- No automatic export, no scheduled job, no API pull of reports.
- The recipient fills a Nancy form in a separate local tool, choosing only taxonomy values and coarse dates (year or year-month). No free text.
- A second person approves (two-person rule) if staffing allows; otherwise record the exception.

## Steps
1. Confirm from Patch 01 how recipients access reports and what, if anything, a script could legitimately do. If nothing, the gate is a manual form.
2. Build a local web or CLI form that outputs a record valid against the generated schema (Patch 05).
3. Add the risk checklist, derived from the threat model: rare combination of values, small employer or group, single named litigant, minors, public media coverage, unique timing.
4. Compute a simple uniqueness warning against already-promoted records (k-anonymity style): warn when fewer than k records share the same combination of quasi-identifying fields. Choose k in Patch 18 with Kamanau.
5. Require an explicit "I checked the risks" confirmation per flagged item. Record who approved by role, not name.
6. Append a `promoted` ledger event with the record's commitment; store the record encrypted with a per-record key (Patch 07).
7. Test with synthetic reports, including deliberately risky ones that must be blocked or flagged.

## Acceptance checklist
- [ ] No free-text field in the output
- [ ] Risky synthetic cases are flagged, and blocked cases cannot be promoted without an override that is logged
- [ ] Ledger event written, keys per record
- [ ] External security review requested before any real use

## Pitfalls
Building an exporter because it is technically possible. Keep the human in the loop.
