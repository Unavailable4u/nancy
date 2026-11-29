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
- [ ] Each mapped term has a relation type and a source
- [ ] Unmapped Nancy fields are listed as extensions
- [ ] The OECD attribution and adaptation notice are in the docs
- [ ] `crosswalk-check` passes in CI

## Pitfalls
Forcing a mapping that does not fit. `none` is a valid and useful answer.
