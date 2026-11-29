# PATCH 15: Clause tagging and scaling the terms collection

**Track:** Year · **Estimate:** 5 days · **Depends on:** 09, 11 · **Branch:** `patch/15-tagging`

## Goal
Scale the terms collection to dozens of products and tag clauses (data licence, sale or sharing, deletion rights, "anonymised" claims, model training, law-enforcement access, corporate transfer). LLM assistance is allowed; every tag must be human-verified and the accuracy published.

## Fixed decisions
- Tag schema derived from Science's coding columns and Nancy's taxonomy (see Patch 11).
- An LLM proposes tags with the quoted location; a human accepts or corrects each. Unreviewed tags are never published.
- Use a local open-weight model or a hosted model without sending anything sensitive (policies are public, but keep the choice documented). Record model and prompt versions.
- Report precision and recall against a hand-labelled gold set.

## Steps
1. Choose 20 policies and hand-label them yourself (gold set), twice, a few days apart, and measure your own agreement.
2. Write the tag definitions with positive and negative examples, in English and Spanish.
3. Build the pipeline: version text in, proposed tags with passage offsets out, review UI or CSV round trip.
4. Evaluate on the gold set and publish the numbers, failures included, in `docs/tagging-evaluation.md`.
5. Grow the collection: seed from the public list of consumer neurotech products you can find; ask the Science reporter whether their product list can be shared; add Latin American products.
6. Add a rule that any tag on a policy change must be re-reviewed.

## Acceptance checklist
- [ ] Gold set and agreement numbers published
- [ ] Every published tag has a human reviewer recorded by role
- [ ] Model, prompt and version recorded per run
- [ ] Spanish tag definitions reviewed by a native speaker

## Pitfalls
Trusting fluent output. Science's reporter found the LLM mostly right but still checked all of it; do the same.
