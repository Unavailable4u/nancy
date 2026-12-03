<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Taxonomy changelog

Versions are `MAJOR.MINOR.PATCH` and live in [`VERSION`](VERSION). `nancy taxonomy validate`
checks that the version has an entry here.

Rules that every release follows:

- A term id is stable. Ids are never reused.
- Terms are never deleted after release. A retired term is marked `deprecated: true` and names
  its `replaced_by` term in the same axis.
- Adding a term or axis bumps the minor version. Rewording a definition without changing its
  meaning bumps the patch version.
- Spanish text stays `es_review: pending` until a native reviewer signs it off.

## Unreleased

No term or axis changed, so the version stays 0.1.0 (Patch 11).

### Added

- `crosswalk/`: draft mappings to the OECD common AI incident reporting framework, the Science
  policy-coding columns and the Externado instruments database, with local copies of the target ids.
  ISO/IEC 25870 is recorded as pending.
- `clause_tags.yaml`: eight provisional clause tag ids for Patch 15.
- `clause_tags.yaml` (Patch 15): each clause tag now has a label, a definition, a boundary, and
  invented positive and negative examples, in English and Spanish. All Spanish text is
  `es_review: pending`. No term or axis changed, so the version stays 0.1.0.

### Removed

- The unused `crosswalk` placeholder on terms. Mappings never go inside the axis files.

## [0.1.0] - 2026-11-30

First draft, written for Patch 03. Not yet reviewed by Kamanau or a native Spanish reviewer.

### Added

- Ten axes, 66 terms, in English and Spanish: `data_layer`, `permanence`, `context`,
  `affected_group`, `right_affected`, `harm_type`, `harm_status`, `consent_quality`, `regime`,
  `remedy_status`. The ids come from the starting proposal in `docs/patches/PATCH-03-taxonomy.md`.
- Every term has `status: draft` and `es_review: pending`. Spanish text where a legal term needs
  a lawyer or a native reviewer carries a `TODO(es-legal)` marker.
- Every term has at least one source: a URL, a DOI, or `authors' judgement` where no external
  source defines the term.
- `taxonomy/schema/axis.schema.json`, a JSON Schema (draft 2020-12) for one axis file.

### Notes on this release

- The six harm types from the Emotiv protection action (`reidentification` to `purpose_creep`)
  are cited to the Frontiers in Psychology analysis of the ruling (doi:10.3389/fpsyg.2024.1330439),
  which lists them in its section 2.1. That paper's own rol for the ruling is wrong (see
  `docs/research/verified-facts.md`); the taxonomy does not use it.
- The `regime` axis records what a case cites, not what applies. It says nothing about whether an
  instrument is in force, because the start date of Law 21.719 changed after Law 21.855
  (`docs/research/verification-notes.md`, item 6). Applicability by date belongs to Patch 17.
- `neurorights_bill_13828` is kept as the starting list proposes; the bill's current status is
  still unverified and becomes a field in Patch 17.
- `coerced_collection` has no external source yet (`authors' judgement`).
