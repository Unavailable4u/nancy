# PATCH 04: Public case seed set

**Track:** LOI · **Estimate:** 1 day · **Depends on:** 01, 03 · **Branch:** `patch/04-cases`

## Goal
Code three public Chilean cases in the taxonomy, with sources. This tests the taxonomy on real material with no reporter risk and becomes the project's first dataset.

## Cases
1. **Girardi v. Emotiv** (brain data, Supreme Court ruling, 9 Aug 2023). Take the identifiers from the court's own page (see Patch 01; the sources disagree).
2. **Worldcoin** (iris scans of minors). Research in Patch 01 first. If you cannot find primary material, code it as "limited public information" and say so.
3. **Roblox with Persona** (facial scan for age verification of minors). Admitted by the Supreme Court on 24 Nov 2026 per one news source; confirm.

## Fixed decisions
- Only public records and reputable reporting, each with URL and retrieval date.
- **Never name or describe a minor or private person.** Use roles ("a 12-year-old user") only where the public source does, and never add detail.
- Do not store copies of articles or judgments in the repo. Store URL, retrieval date and a SHA-256 of what you saw, plus a Wayback link when possible.
- Code what the public record says, not what you think happened. Use `unknown` freely.

## Steps
1. Write `schemas/case.schema.json`: `slug`, `title`, `jurisdiction`, `court_or_body`, `identifiers[]` (type, value, source), `dates` (filed, decided, other), `parties` (organisations only), `coding` (one entry per axis, value ids from the taxonomy plus `confidence: high|medium|low` and `evidence` pointer), `remedy_sought`, `remedy_outcome`, `open_questions`, `sources[]` (url, retrieved, sha256, archive_url).
2. Add `nancy cases validate` that loads `cases/public/*.yaml`, checks the schema, and checks every coded value exists in the taxonomy.
3. Code each case. Rules:
   - Every coded value needs an `evidence` pointer to a source and passage location (page or heading), not a quote longer than a short phrase.
   - For Roblox, code `remedy_sought` including the request for certified deletion and note the "ISO 27001" wording as the petition's framing.
   - Add `open_questions` such as "was the deletion order complied with?"
4. Wait at least 48 hours, then re-code each case blind (do not look at your first pass). Compare. Record disagreements in `cases/public/CODING-NOTES.md` and refine ambiguous taxonomy terms in a follow-up commit (bump taxonomy minor version).
5. Write `cases/public/README.md`: what this dataset is, its licence, how to cite, what it must not contain.
6. Add a `nancy cases summary` command that prints counts by axis value (useful for the LOI traction statement).

## Deliverables
Three case files, case schema, validator and summary commands, coding notes, README.

## Acceptance checklist
- [ ] `nancy cases validate` passes
- [ ] Each case has at least two sources with retrieval dates
- [ ] No private person or minor is named or described beyond the public role
- [ ] Re-coding done; disagreements noted; taxonomy adjusted if needed
- [ ] `nancy cases summary` prints sensible counts

## Tests to write
Unknown taxonomy id fails; missing source fails; valid case passes; summary counts match a fixture.

## Commit and PR
`feat(cases): three public cases and validator`.

## Pitfalls
- Single-source facts (Roblox) must be labelled as such.
- Do not turn the dataset into legal analysis.

## If you are stuck
Paste a case YAML and ask where the coding looks unsupported.
