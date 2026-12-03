# Clause tagging: evaluation

- **Status: not measured.** No gold set has been labelled and no model has been run on any policy. This page has **no numbers on purpose**; it will have them when the work in [the guide](guides/clause-tagging.md) has been done. Patch 15 asks for the numbers to be published **with the failures included**.
- **Tool:** `nancy tagging evaluate` writes the tables below from real files, and `nancy tagging agreement` writes the agreement section. Paste their output here; do not type numbers by hand.
- **Decision record:** [ADR-0011](decisions/ADR-0011-clause-tagging.md).

## What will be reported, and how to read it

**Gold set.** Twenty policies, hand-labelled, twice, a few days apart, by the same person (Patch 15 step 1). Each label is a tag and the quote of the passage. The gold files record the SHA-256 of the exact text labelled, so a number here always names the text it was measured on.

**What is compared.** The model's proposals **before** a person reviews them. That is the model's accuracy, not the accuracy of the published tags: those have been checked by a person.

- **Precision** is the share of proposals that match a gold passage. It tells a reviewer how many rows they will reject.
- **Recall** is the share of gold passages that the model proposed. It tells a reader how much a reviewer was **never shown**: a missed passage is not in the review file, so only the gold set finds it.
- A proposal **matches** a gold passage when the tag is the same and the spans overlap by at least half of their union. Each passage matches at most one other.
- **Thrown away at import** counts model answers that named an unknown tag, or quoted text that is not in the document, or not unique in it. A model that quotes loosely loses recall silently if this count is not shown.
- English and Spanish are reported separately. The definitions were written in both languages, and a model that does well in English says nothing about Spanish.

**Agreement.** The two labellings of the same documents are compared passage by passage, and with Cohen's kappa over "does this document carry this tag". A high figure shows the labeller is consistent with themselves; it does not show the labels are right, and one person labelling twice shares their own blind spots.

## Results

### Agreement between the two labellings

Not measured.

### Model proposals against the gold set

Not measured. One section per run setting (model, version, hosting, prompt, definitions) and language will go here, each with a table of this form:

| Tag | Precision | Recall | Right | Wrong (to reject) | Missed |
|---|---|---|---|---|---|
| *(one row per tag, from `nancy tagging evaluate`)* | | | | | |

### Failures

Not measured. This section will list, from the gold set, the passages the model missed and the proposals a reviewer rejected, grouped by cause, with the quote of each, so a reader can judge whether the tag definitions or the model is at fault.

## What the numbers will not show

- They are measured on public policies of the products in the gold set. They say nothing about policies of other products, other years or other languages.
- Twenty documents give wide uncertainty for any single tag; a tag that appears in three of them has a recall based on three passages.
- A tag records what a policy says, not whether it is true, lawful or honoured. Nothing here evaluates a company's behaviour.
- A role on a review is a label, not proof that a particular person did it.

## Checklist from Patch 15

| Item | State |
|---|---|
| Gold set and agreement numbers published | **No.** Tooling done; no labels exist. |
| Every published tag has a human reviewer recorded by role | **Enforced by the tool** (a decision without a role is refused, as is `system`); no tags published yet. |
| Model, prompt and version recorded per run | **Enforced by the tool** (`nancy tagging import` records them with hashes); no runs yet. |
| Spanish tag definitions reviewed by a native speaker | **No.** All eight are `es_review: pending`. |
