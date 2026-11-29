# PATCH 05: Taxonomy compiler

**Track:** LOI · **Estimate:** 1.5 days · **Depends on:** 03, 04 · **Branch:** `patch/05-compiler`

## Goal
`nancy taxonomy build` turns the taxonomy into usable artefacts, so the taxonomy drives real intake and analysis.

## Outputs, in priority order
1. **JSON Schema** for an incident record (de-identified, Nancy side). Always built.
2. **Human-readable docs** (`build/docs/taxonomy.en.md`, `.es.md`). Always built.
3. **Uwazi thesaurus CSVs**, one per axis. Format verified in Patch 01.
4. **GlobaLeaks questionnaire JSON**. Experimental: only if Patch 01 showed import works.

## Fixed decisions
- Builds are deterministic: same input, same bytes (sorted keys, stable ordering, no timestamps in output).
- Output goes to `build/` (gitignored), except golden test fixtures in `tests/golden/`.
- The taxonomy is the only input. Never edit generated files by hand.

## Steps
1. Create `src/taxonomy/build.rs` with one function per output, and a `build_all(out_dir)`.
2. **Incident JSON Schema:** one property per axis, enum of term ids, plus `taxonomy_version`, `record_id` (opaque), `occurred_period` (year or year-month only, to limit identifiability), `free_text` **intentionally absent** from the de-identified schema. If analysts need notes, they go in the intake tool, not here.
3. **Docs:** table per axis with id, label, definition in each language, and a "Spanish review pending" flag.
4. **Uwazi CSV:** use the structure you recorded in Patch 01 (labels per language, nested groups if relevant). Include a README explaining how to import.
5. **GlobaLeaks questionnaire (experimental):**
   - Export a small questionnaire from your local GlobaLeaks (Patch 01) and study the JSON.
   - Generate a questionnaire with one step per axis group and select-box fields whose options are terms, with Spanish and English labels.
   - Load it into your local instance. If import fails, write down exactly why in `docs/research/globaleaks-import-notes.md`, ship outputs 1 to 3, and move on.
   - Do not collect free-text identifying fields. Keep the free-text field the intake tool already provides, with a warning text about not including names.
6. Add CLI: `nancy taxonomy build --out build/`.
7. Golden tests: build into a temp dir, compare to `tests/golden/*` files; document how to regenerate (for example `UPDATE_GOLDEN=1 cargo test`, or a script).
8. Round-trip check: generate a valid example record for each of your three public cases and validate it against the generated JSON Schema.

## Deliverables
Compiler, CLI command, generated schema and docs, Uwazi CSVs, GlobaLeaks questionnaire (or documented failure), golden tests.

## Acceptance checklist
- [ ] Two builds produce identical bytes
- [ ] The three public cases validate against the generated schema
- [ ] Uwazi CSV imported into a test instance, or the reason it could not is documented
- [ ] GlobaLeaks questionnaire loads, or the failure is documented
- [ ] No free-text field exists in the Nancy-side schema

## Tests to write
Determinism; golden files; unknown-language handling; schema rejects an unknown term id; each public case validates.

## Commit and PR
`feat(taxonomy): compiler to schema, docs, Uwazi CSV and questionnaire`.

## Pitfalls
- Spending days on the questionnaire format. Timebox to half a day, then document and move on.
- Adding fields because the tool allows them. Every extra field is extra re-identification risk.

## If you are stuck
Paste the exported questionnaire JSON (synthetic only) and the import error.
