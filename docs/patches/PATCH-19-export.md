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
