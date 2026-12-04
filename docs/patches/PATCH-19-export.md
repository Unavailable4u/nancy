# PATCH 19: Export to OECD and ISO formats

**Track:** Year (stretch) · **Estimate:** 3 days · **Depends on:** 11, 18 · **Branch:** `patch/19-export`

## Goal
Export approved public records in the OECD common reporting format (29 criteria, 7 mandatory) and the ISO/IEC 25870 data elements if published, so Chilean cases reach global trackers.

## Steps
1. Use the Patch 11 crosswalk to build a mapping file and exporter.
2. Fill mandatory OECD fields from the record and mark Nancy extension fields as additional information.
3. Human approval per record before export. No automatic submission.
4. Test: every public case exports to a valid OECD record; missing mandatory values block the export with a clear message.
5. Contact OECD and AIID maintainers about submission routes. Note their reply.

## Acceptance checklist
- [ ] Exports validate against the OECD field list
- [ ] Human approval recorded in the ledger
- [ ] Contact with maintainers logged

## Pitfalls
Submitting reporter-derived records. Only exports approved for publication.

## Notes from the patch (2026-12-05)

- **Built:** `nancy export check | preview | approve | write | validate`
  ([guide](../guides/export.md), [ADR-0015](../decisions/ADR-0015-export.md)).
- **Checklist left unticked on purpose:**
  - *Validation:* records are checked against the local copy of the list, which is still
    `secondary`. Compare it with Table 2.2 before ticking.
  - *Approval:* the mechanism and tests exist; no real record has been approved.
  - *Contact:* not made. Routes and drafts are in [`export-contacts.md`](../export-contacts.md).
- **Step 2 differs:** the record cannot supply criteria 1, 2, 3, 4, 10 and 11, so a person writes
  them. Only criterion 7 of the mandatory seven comes from the case record.
- **Step 4 is met only with synthetic values:** the tests export all three public cases with
  SYNTHETIC text. The shipped sheets are blank, so the real cases are blocked.
- **ISO/IEC 25870:** not published; no exporter.
- Adds the ledger event `export_approved` (a format change, see the ADR).
