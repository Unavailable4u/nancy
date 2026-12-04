# ADR-0015: OECD export of public cases, and a ledger event for approval

- **Status:** proposed (accept on merge of Patch 19)
- **Date:** 2026-12-05
- **Decided by:** maintainer, on review of the Patch 19 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 19 guide](../patches/PATCH-19-export.md) asks for an export of approved public records,
approval recorded in the ledger, and a block when a mandatory value is missing.
[Three mandatory criteria](../crosswalk-gaps.md) have no source in a case record, two more need a
judgement, and the ledger (ADR-0003) had no event that means "approved for export".

## Options considered
**Missing values**
- Add fields to the case schema. Mixes one framework's judgements into the coded record.
- Generate them from the coding. Would put unreviewed statements about real cases and companies
  into a global tracker.
- A separate sheet per case, written by a person. Chosen.

**Recording approval**
- A file beside the case. Not "in the ledger" and trivially edited.
- Reuse an existing event such as `promoted`. Would make the ledger say something untrue, and
  `promote audit` would flag it.
- A new event type, `export_approved`. Chosen.

## Decision
- Only records in `cases/public` can be exported. The export code opens no key store or payload
  store, so reporter-derived records are out of reach.
- Mandatory values with no source come from `export/oecd/records/<case>.yaml` and
  `submitter.yaml`. Missing ones block. Severity is limited by the case's `harm_status`.
- New event type `export_approved`. It is not a lifecycle step. The commitment covers the case, the
  format, the SHA-256 of the record's canonical bytes and the approver's role. `system` is refused.
  Each entry gets a fresh random `case_id`, so nothing links it to an intake record.
- Approvals go in their own ledger by convention. The tool does not enforce this.
- No ISO/IEC 25870 exporter while the standard is unpublished.
- No submission code.

## Consequences
- **Ledger format change.** `v` stays `1` and the nine fields are unchanged, but ADR-0003's list of
  event types grows by one. A build or verifier from before this patch **rejects** a ledger that
  holds `export_approved`. Keeping approvals in a separate ledger keeps case ledgers readable by
  older builds. Both verifiers are updated.
- `nancy ledger append` can still write the event, as it can any event. An entry alone is not an
  export approval: `export write` also needs the matching approval file and record.
- The record layout is version 1 of `nancy-oecd-export`, Nancy's own. If the OECD publishes a
  submission format, add a converter and bump the version.
