# PATCH 03: Taxonomy v0

**Track:** LOI · **Estimate:** 2 days · **Depends on:** 01, 02 · **Branch:** `patch/03-taxonomy`

## Goal
A bilingual, versioned taxonomy of mental and biometric privacy incidents in YAML, plus a validator that fails loudly on mistakes.

## Why it matters
Everything else (questionnaire, ledger events, tracker tags, gap reports) is generated from or checked against this file. It is the project's source of truth.

## Fixed decisions
- One YAML file per axis under `taxonomy/v0/axes/`.
- Every term has `id` (snake_case, stable), `label` and `definition` in `en` and `es`, `status` (`draft`, `reviewed`), `es_review` (`pending`, `done`), and `sources`.
- Terms are never deleted after release, only `deprecated: true` with a replacement.
- Spanish text is marked `es_review: pending` until a native reviewer signs off.

## Proposed axes (starting point; Kamanau co-designs later)

| Axis | Starting terms |
|---|---|
| `data_layer` | `raw_signal`, `derived_metric`, `inferred_mental_state`, `model_embedded`, `biometric_template`, `identity_linked` |
| `permanence` | `structural`, `functional`, `unknown` |
| `context` | `consumer_recreational`, `workplace`, `education`, `wellness_nonmedical`, `state_or_law_enforcement`, `identity_verification`, `gaming_or_social_platform`, `research` |
| `affected_group` | `adult_consumer`, `worker`, `minor`, `person_with_condition`, `other` |
| `right_affected` | `mental_privacy`, `mental_integrity`, `cognitive_liberty`, `identity_continuity`, `data_protection`, `consumer_rights`, `non_discrimination`, `other` |
| `harm_type` | `reidentification`, `breach_or_hacking`, `unauthorized_reuse`, `commercialization`, `surveillance`, `purpose_creep`, `model_training_use`, `coerced_collection` |
| `harm_status` | `realized`, `potential`, `unknown` |
| `consent_quality` | `none`, `bundled_in_terms`, `conditioned_on_service`, `specific_purpose`, `withdrawable`, `guardian_consent_missing`, `unclear` |
| `regime` | `const_art19_n1`, `law_19628`, `law_21719`, `consumer_law_19496`, `health_authority_rules`, `neurorights_bill_13828`, `foreign_law`, `none_applicable` |
| `remedy_status` | `none_sought`, `request_sent`, `no_response`, `response_received`, `litigation_filed`, `order_issued`, `attestation_received`, `challenge_passed`, `challenge_failed`, `closed` |

Origins: the six harm types in the Emotiv petition (reidentification, hacking, unauthorized reuse, commercialization, surveillance, purpose capture) plus two found in later cases (`model_training_use`, `coerced_collection`); structural versus functional from the ruling analysis; consent quality from the "free licence as counter-performance" argument. Mark any term you add with its source.

Note: `regime` values depend on the unverified bill status from Patch 01. Keep `neurorights_bill_13828` but include its status as a field in Patch 17.

## Steps
1. Create the layout:
   ```
   taxonomy/
     v0/
       axes/data_layer.yaml ...
       VERSION            # "0.1.0"
       CHANGELOG.md
     schema/axis.schema.json
   src/taxonomy/{mod,model,loader,validate}.rs     (add `pub mod taxonomy;` to src/lib.rs)
   tests/taxonomy_validate.rs
   ```
2. Write `axis.schema.json` (JSON Schema, draft 2020-12): axis `id`, `label`, `description`, `terms[]`; term fields as in Fixed decisions; `crosswalk` object optional (filled in Patch 11).
3. Write each axis YAML. For each term write definitions in both languages. Keep Spanish plain and legally cautious; do not translate legal terms by guesswork, leave `TODO(es-legal)` and ask the reviewer.
4. Implement `loader.rs` (load all axes into structs that derive `serde::Deserialize`; use `#[serde(deny_unknown_fields)]` so typos fail loudly) and `validate.rs` with these checks:
   - ids unique within the axis and snake_case
   - both languages present and non-empty
   - every term has at least one source (URL, paper DOI or "authors' judgement" explicitly)
   - `deprecated` terms name a replacement
   - no unknown keys
5. Add `nancy taxonomy validate [--path taxonomy/v0]` to the CLI; exit code 1 on errors with readable messages (`axis.term: problem`).
6. Write the changelog entry for 0.1.0 and bump `VERSION`.
7. Dry-run with one friend or Kamanau contact: can they code a made-up case with your axes in under five minutes? Note confusing terms.

## Deliverables
Taxonomy YAMLs, schema, validator, CLI command, changelog, tests.

## Acceptance checklist
- [ ] `nancy taxonomy validate` passes on the shipped taxonomy
- [ ] Each failure rule has a test that triggers it
- [ ] All Spanish text is marked `es_review: pending`
- [ ] Each term has a source or explicit "authors' judgement"
- [ ] A dry-run coder gave feedback, and you recorded it

## Tests to write
Duplicate id; missing Spanish; empty definition; bad id format; unknown key; deprecated without replacement; valid minimal axis passes.

## Commit and PR
`feat(taxonomy): v0 axes and validator`.

## Pitfalls
- Over-engineering. Ten axes is already a lot. Cut terms you cannot define in one sentence.
- Mixing "what happened" (incident) with "what was decided" (remedy). Keep `remedy_status` separate from `harm_status`.
- Locking in legal claims. The taxonomy describes categories, not legal conclusions.

## If you are stuck
Paste one axis file and ask "which terms overlap, and what is missing for a case like X?".
