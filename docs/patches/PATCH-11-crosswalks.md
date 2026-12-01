# PATCH 11: Crosswalks

**Track:** Year · **Estimate:** 3 days · **Depends on:** 03, 05 · **Branch:** `patch/11-crosswalks`

## Goal
Map each taxonomy term to OECD criteria, ISO/IEC 25870 elements (once the standard's status is confirmed), the Science policy-coding columns and Externado instrument IDs, so Chilean cases can reach global trackers and be compared with company-policy research.

## Fixed decisions
- Crosswalks live in `taxonomy/v0/crosswalk/*.yaml`, one file per target, never inside the axis files.
- Every mapping has a `relation`: `exact`, `broader`, `narrower`, `partial`, `none`.
- OECD material is adapted under CC BY 4.0: cite it and add the required adaptation notice in the docs.

## Steps
1. List the OECD 29 criteria (paper Table 2.2) and mark which of ours map: harm type, affected stakeholders, rights impact, actions taken, severity, country, date.
2. List what OECD cannot express: data layer, structural vs functional, consent quality, regime, remedy status. These are Nancy's extension fields; document them as such.
3. Map Science's policy columns (brain data mention, sell or trade forbidden, police or government access, algorithm mentioned, corporate transfer) to clause tags used in Patch 15.
4. Add Externado instrument IDs once you have decided how to cite the database (a stable record link or a local list of IDs).
5. Write `nancy taxonomy crosswalk-check` to verify every referenced target id exists in a local copy of the target's list.
6. Document gaps in `docs/crosswalk-gaps.md`; they are candidate contributions back to OECD or ISO work.

## Acceptance checklist
- [x] Each mapped term has a relation type and a source
- [x] Unmapped Nancy fields are listed as extensions
- [x] The OECD attribution and adaptation notice are in the docs
- [ ] `crosswalk-check` passes in CI (step added; tick after the first green run)

## Pitfalls
Forcing a mapping that does not fit. `none` is a valid and useful answer.

## Notes from doing the patch (2026-12-01)
- Method and attribution: [`../crosswalks.md`](../crosswalks.md). Gaps: [`../crosswalk-gaps.md`](../crosswalk-gaps.md). Decisions: [ADR-0007](../decisions/ADR-0007-crosswalks.md).
- **Step 1 is not checked against Table 2.2.** The publisher's site refused the automated fetch; the criteria were read from an OECD slide deck. Compare them with the paper before relying on the mapping.
- Step 1 asks about date and actions taken. The case record has no date of first occurrence (`none`), and `remedy_status` stays an extension (step 2); only the free-text `remedy_outcome` maps to actions taken.
- Step 2 found three mandatory OECD criteria with no Nancy source. Settle them before Patch 19.
- Step 4: Externado ids are a local list (ADR-0007).
- ISO/IEC 25870 is still unpublished, so nothing is mapped to it.
