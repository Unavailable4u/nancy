# ADR-0011: Clause tagging

- **Status:** proposed. **Not signed off.** Several choices below were made by the drafter, not by the patch guide, and are flagged for the maintainer (section "Choices the drafter made"). The Spanish definitions need a native speaker, and the accuracy numbers do not exist yet (see "What is not done").
- **Date:** 2026-12-03
- **Decided by:** maintainer, on review of the Patch 15 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 15 guide](../patches/PATCH-15-clause-tagging.md) fixes four things: an LLM may propose tags with the quoted location and a human accepts or corrects each one; unreviewed tags are never published; the model and prompt versions are recorded and the choice of model is documented; precision and recall are reported against a hand-labelled gold set.

What the repository already held:
- The terms collection design ([Patch 09](../patches/PATCH-09-terms-collection.md)): an Open Terms Archive collection, whose *versions* repository holds one text file per document and per change.
- Eight provisional clause tag ids in `taxonomy/v0/clause_tags.yaml`, which the Science crosswalk ([Patch 11](ADR-0007-crosswalks.md)) maps from.
- **Red line 12**, which allows public company terms to be sent to a model for tagging "only as Patch 15 allows, with model and prompt versions recorded", and **red line 13**, with `cargo deny` banning HTTP client crates, so Nancy has no network code.
- The pattern of [Patch 14](ADR-0010-evidence-receipts-and-anchoring.md): Nancy works on files and hashes, and the step that needs the network is done by a person.

## Decision

### 1. Nancy proposes nothing itself: a person runs the model
`nancy tagging prompt` prints the text to give a model. `nancy tagging import` reads the model's answer from a file. Nancy never calls a model, so red lines 12 and 13 stay as they are and no new dependency is needed. A local open-weight model is the default recommendation, because then no policy text leaves the machine. A hosted model is allowed (red line 12 says so) and is recorded as `hosted`.

### 2. The model gives a quote, and Nancy finds the offsets
Models count characters badly. The prompt asks for the exact quote. Nancy looks for it in the text, requires it to occur **exactly once**, and computes the offsets itself. Offsets are Unicode characters (not bytes), counted from 0, half-open. An entry whose quote is not in the text, is not unique, or has an unknown tag is thrown away and **counted and listed**, never hidden. The count is part of the evaluation.

### 3. A review is tied to the SHA-256 of the exact text
Every proposal, every review row and every published tag carries the hash of the text it is about. `status` and `publish` re-read the current text. If its hash differs, every tag on the old text is **stale**: it is not published, and the document needs a new run and a new review. This is Patch 15 step 6 ("any tag on a policy change must be re-reviewed") with no list of changes to keep and no way to forget one. `status --strict` exits 1 when anything is undecided or stale, so a scheduled job or CI can enforce it.

### 4. The reviewer is a role, and the limit is written into the output
A decision needs a `reviewer_role` of `recipient`, `custodian`, `lawyer` or `maintainer`, the same roles as the ledger. `system` is refused. A role is a label: nothing proves that a particular person with that role did the review. This is the same limit as the promotion gate (red line 4), and the published file says so in a `limits` field, together with `spanish_definitions_reviewed` and whether the document was fully reviewed.

### 5. The review file is a CSV
A reviewer opens it in a spreadsheet. The columns that say what was proposed (document, text hash, run, tag, offsets, quote) are checked against the run on read, so an edit to them is an error, not a silent change. The writer puts a quote mark in front of any cell that starts with `=`, `+`, `-` or `@`, because the cells hold other people's text and a list item that begins with a dash would otherwise run as a formula in the spreadsheet. The reader accepts `,` or `;` as the separator (Spanish-locale spreadsheets save with `;`) and the byte-order mark of "CSV UTF-8". A property test checks that any cell survives a write and a read.

### 6. Files are never overwritten
A run, a review file and a published file each go to a name that must not exist. A second `review-export` cannot destroy the first one's decisions.

### 7. The gold set is a file of quotes
A person writes the gold labels as `{tag, quote}` pairs. Nancy locates them, so the labeller counts nothing and a mistyped quote is an error. The same documents are labelled twice, a few days apart (step 1), and `nancy tagging agreement` compares the two files. The gold file records the text hash, so a labelling applies to one exact text.

### 8. What is measured
`nancy tagging evaluate` compares the model's proposals **before review** with the gold set, per run setting (model, version, hosting, prompt hash, definitions hash) and per language: precision, recall, and the counts behind them, per tag, with the entries thrown away at import. It does not measure the published tags: those have been checked by a person and are not the model's accuracy. The model's precision is the share of review rows a person accepts; its recall is how many gold passages it showed the reviewer at all.

## Choices the drafter made, for the maintainer to confirm
1. **Nancy runs no model.** The guide says "record model and prompt versions" and allows a local or hosted model, but does not say whether Nancy should call it. Staying offline keeps red lines 12 and 13 true. The cost is a manual hand-off for each document.
2. **A passage matches when the spans overlap by at least half of their union (IoU 0.5), with the same tag.** The guide does not say how to match. Stricter or looser rules change every number. The threshold is a constant in `src/tagging/eval.rs` and is printed in every report.
3. **Agreement is reported as the share of matching passages per tag and as Cohen's kappa over "does this document carry this tag".** Kappa is undefined when one labelling says the same thing for every pair, and Nancy prints "undefined" rather than 1.0. The unit of agreement could instead be the sentence; that needs a sentence splitter and would be a second choice to defend in two languages.
4. **The definitions' example sentences are invented**, not quoted from any policy, so no company is described or quoted in the taxonomy.
5. **The tag definitions' boundaries are the drafter's reading of the eight tag descriptions.** For example, "sale or sharing" includes a promise *not* to sell, and "law-enforcement access" excludes breach notification to a regulator. The gold-set labelling is where these will be tested; expect changes after the first round.
6. **Re-review is per document version, not per clause.** A one-word change to a policy makes every tag on it stale. This is the safe reading of step 6. Patch 16 (claims diff) is the place to make re-review lighter by showing which clauses changed.

## What is not done
These are Patch 15 steps and checklist items that need a person, and **this patch does not do them**:
- **The gold set** (step 1): 20 policies labelled by hand, twice, a few days apart. The tooling to load and compare them exists. There are no labels and no agreement numbers.
- **The accuracy numbers** (step 4): [`docs/tagging-evaluation.md`](../tagging-evaluation.md) is a template that says "not measured". No model has been run on any policy.
- **The Spanish definitions** (step 2): written in Spanish by the drafter and marked `es_review: pending`. A native speaker must review all eight before the checklist is met. `nancy tagging check-definitions` says how many are pending.
- **Growing the collection** (step 5): no products have been added. The collection lives in its own repositories ([Patch 09](../patches/PATCH-09-terms-collection.md)); the [guide](../guides/clause-tagging.md) lists the steps.

## Consequences
- Nothing is published without a person's decision, and nothing survives a change to the text it was decided on.
- Because Nancy is offline, a mistake in how a model is run (a different prompt than the one hashed, say) is not caught: the prompt hash is the hash of the template file the person says they used. The run record is only as honest as the person importing it.
- The model's answers are kept only as quotes of public text, so nothing in the proposals or reviews is reporter-derived (red line 12).
