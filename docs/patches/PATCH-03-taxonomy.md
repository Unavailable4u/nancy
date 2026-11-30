# PATCH 03: Taxonomy v0

**Track:** LOI · **Estimate:** 2 days (+2 hours for optional add-on A) · **Depends on:** 01, 02 · **Branch:** `patch/03-taxonomy`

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

## Add-on A: guardrail checks in CI (optional, about 2 hours, cut early)

**Why:** most red lines in `docs/security/red-lines.md` are "Policy only" or "Planned test". Three cheap checks turn some of them into things a reviewer can watch fail. Do this **before** this patch adds its first new crates, so everything that follows is guarded. The add-on acceptance list below does not block the patch.

1. **Forbidden files (red lines 6 and 16).** `.gitignore` can be bypassed with `git add -f`, so check what git actually tracks. Add `scripts/check-no-forbidden-files.sh`:
   ```bash
   #!/usr/bin/env bash
   set -euo pipefail
   bad=$(git ls-files | grep -E '(^data/private/|\.key$|\.pem$|(^|/)\.env|(^|/)keystore/|(^|/)ledger\.jsonl$|\.(sqlite|db)$)' || true)
   if [ -n "$bad" ]; then
     echo "Tracked files that must never be committed:"; echo "$bad"; exit 1
   fi
   echo "ok: no forbidden tracked files"
   ```
   CI should also run the `detect-private-key` hook from `.pre-commit-config.yaml`, because that config only runs where pre-commit is installed: `pipx run pre-commit run detect-private-key --all-files`.
2. **Claims lint (red line 14).** Add `scripts/claims-lint.sh`. It fails on words that promise more than the design supports, in the README, `docs/` and `taxonomy/`. Files that explain the rule (`red-lines.md`, the patch guides) and research notes that quote other people's claims are skipped. A line that must quote a banned phrase carries `claims-lint: ok`. A line that negates the phrase ("not tamper-proof") passes.
   ```bash
   #!/usr/bin/env bash
   set -euo pipefail
   export LC_ALL=C.UTF-8
   pattern='immutable|tamper[- ]proof|unhackable|100% secure|military[- ]grade|verified deletion|legally deleted|inmutable|eliminación verificada|borrado verificado'
   hits=$(grep -rniE "$pattern" README.md docs taxonomy 2>/dev/null \
     | grep -v -e '^docs/security/red-lines\.md:' -e '^docs/patches/' -e '^docs/research/' \
     | grep -v -e 'claims-lint: ok' \
     | grep -viE '(not|never|isn.t) +(\*\*)?tamper[- ]proof' || true)
   if [ -n "$hits" ]; then
     echo "Over-strong claims (say: tamper-evident, attested, challenged):"; echo "$hits"; exit 1
   fi
   echo "ok: no over-strong claims"
   ```
   It only catches the words in its list. Add words you catch yourself overusing. `anonymous` is deliberately not in the list: GlobaLeaks' anonymous mode is a real feature, so review that word by hand.
3. **Dependency policy (red lines 12 and 13).** Run `cargo install cargo-deny --locked` and `cargo deny init`. Keep the generated header, because the syntax changes between versions, and set only these parts in `deny.toml`:
   ```toml
   [licenses]
   allow = ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception", "BSD-2-Clause", "BSD-3-Clause", "ISC", "Unicode-3.0", "Zlib", "CC0-1.0"]

   [bans]
   deny = [
       # Red lines 12 and 13: Nancy's CLI has no network code, no analytics, no error reporting.
       { crate = "reqwest" }, { crate = "hyper" }, { crate = "ureq" }, { crate = "isahc" },
       { crate = "curl" }, { crate = "surf" }, { crate = "attohttpc" }, { crate = "minreq" },
       { crate = "sentry" }, { crate = "opentelemetry" },
   ]

   [sources]
   unknown-registry = "deny"
   unknown-git = "deny"
   ```
   This snippet was not run when it was written. If `cargo deny check` reports a syntax error, compare it with the file `cargo deny init` generates. If one of the banned crates is ever genuinely needed, that is an architecture change and needs an ADR (working agreements).
4. Add `make guard` running the three checks (a Makefile needs a tab before each command), call it from `make check`, and add a `guard` job to `.github/workflows/ci.yml` (use `EmbarkStudios/cargo-deny-action@v2` for the dependency check).
5. **Break each check on purpose**, on a scratch branch you do not merge: `git add -f` a file named `x.key`; write "immutable" in the README; add `reqwest` to `Cargo.toml`. CI must turn red each time. Delete the branch.
6. Update the enforcement notes in `red-lines.md` for lines 6, 12, 13, 14 and 16 from "Policy only" or "Review" to "Active", and say what each check does not cover (for example, it cannot see a network call made with `std::net`).

Add-on acceptance (does not block the patch):
- [ ] `make guard` passes on a clean checkout and fails in each of the three break-it cases
- [ ] The `guard` job runs on every pull request
- [ ] Enforcement notes in `red-lines.md` match what the checks really cover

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
