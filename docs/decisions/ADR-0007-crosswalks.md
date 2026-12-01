# ADR-0007: Crosswalk format, and how to cite the Externado database

- **Status:** proposed (accept on merge of Patch 11)
- **Date:** 2026-12-01
- **Decided by:** maintainer, on review of the Patch 11 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 11 guide](../patches/PATCH-11-crosswalks.md) fixes that crosswalks live in `taxonomy/v0/crosswalk/*.yaml`, one file per target, that every mapping has a relation, and that `crosswalk-check` verifies target ids against a local copy. It leaves open where the copies live, which way a relation reads, and how to cite the Externado database. On 1 Dec 2026 the database showed 33 records with no record ids and no per-record permalinks; each record linked to a document whose file name starts with a code such as `CL-01`.

## Options considered
**Citing Externado**
- Link to the database page only. Cannot point at one instrument, so nothing can be checked.
- Use the document URL as the id. Precise, but long, and it contains an upload month that changes if the file is uploaded again.
- A local list keyed by the code at the start of the file name, with the document link beside it. Short and readable; the codes were unique across the 33 records. Chosen. The publisher does not document the codes as identifiers.
- Our own numbering. Would match nothing anyone else uses.

**Local copies of target lists**
- Inside each crosswalk file. Mixes what the publisher says with what we judge.
- A second file per target in `crosswalk/targets/`. Chosen; the top-level folder still holds exactly one crosswalk per target.

**Completeness**
- Check only the ids that are referenced. A new term would pass unnoticed.
- Require a decision for every axis (mapped, or listed as an extension) and every active term of a term-mapped axis. Chosen.

## Decision
- `relation` describes the target compared with the Nancy item, with the values `exact`, `broader`, `narrower`, `partial` and `none`.
- `exact` is refused while a target list says `definitions_read: false`.
- A target that cannot be mapped is a file with `state: pending` and a sourced reason, not an empty or guessed mapping.
- Externado ids are the file-name codes; `targets/externado.yaml` holds id, short official identifier and link, nothing else from the records.
- The `crosswalk` placeholder in the axis schema is removed, so mappings cannot be written into axis files.
- The taxonomy version does not change: no term or axis changed.

## Consequences
- Adding a term or axis now needs a crosswalk decision in the same change.
- If Externado renames a document or publishes real ids, update the list and the mappings together.
- Local copies go stale. Each records when it was read; the check cannot tell.
