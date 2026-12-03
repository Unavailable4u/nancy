# Clause tagging: how to do it

This guide covers [Patch 15](../patches/PATCH-15-clause-tagging.md). The reasons for each rule are in [ADR-0011](../decisions/ADR-0011-clause-tagging.md).

**The short version.** A model proposes tags with the quoted passage. A person decides every one. Nothing unreviewed is published. A tag stops applying the moment the policy text changes. Nancy runs no model and sends nothing: you run the model and give Nancy its answer as a file.

## What you need

- A folder of policy texts: the *versions* repository of the terms collection ([Patch 09](../patches/PATCH-09-terms-collection.md)), where each document is `<Company>/<Document type>.md`. In the commands below `--versions` points at it and `--doc` is the path without `.md`, for example `Example Product/Privacy Policy`.
- A model. **Prefer a local open-weight model**, so no text leaves your machine. A hosted model is allowed because policies are public, but write down which one and why: [red line 12](../security/red-lines.md) allows it only for public company terms, with model and prompt versions recorded. Never send anything that is not a public policy text.
- The tag definitions in `taxonomy/v0/clause_tags.yaml`. Check them first:

  ```bash
  nancy tagging check-definitions
  ```

  It fails if any tag lacks a definition, a boundary or two positive and two negative examples in either language. It also says how many Spanish definitions still wait for a native reviewer.

## 1. Build the gold set (Patch 15 step 1)

Do this **before** looking at any model output, or you will label what the model showed you.

1. Choose 20 policies. Mix products, document types and both languages; include some that mention none of the tags. Write down how you chose them.
2. For each, read the text and note every passage that carries a tag. Copy the quote **exactly** from the text file, including punctuation. A quote must occur once in the document; extend it with neighbouring words if it does not.
3. Write a gold file:

   ```json
   {
     "format": "nancy-clause-gold",
     "format_version": 1,
     "note": "first labelling, 2026-12-10",
     "documents": [
       {
         "doc_id": "Example Product/Privacy Policy",
         "language": "en",
         "text_sha256": "<from: nancy receipt hash 'path/to/Privacy Policy.md'>",
         "tags": [
           { "tag": "sale_or_sharing", "quote": "We do not sell your personal data." }
         ]
       }
     ]
   }
   ```

   `nancy receipt hash` prints the SHA-256 of a file. Nancy refuses a gold file whose hash does not match the text in the versions folder, whose quote is not in the text, or whose tag is not defined. A document with no tags has `"tags": []`.
4. **Do it again a few days later**, from the text alone, in a new file. Do not open the first one.
5. Compare:

   ```bash
   nancy tagging agreement gold-round1.json gold-round2.json --versions path/to/versions
   ```

   Where the two disagree, read the tag's `boundary` in `clause_tags.yaml` and decide whether the definition or your reading was wrong. If you change a definition, the new wording gets a new hash and the model runs below record it.

Keep the gold files out of the model's reach: never include them in a prompt.

## 2. Run a model (Patch 15 step 3)

```bash
nancy tagging prompt --doc "Example Product/Privacy Policy" --language en \
    --versions path/to/versions > prompt.txt
```

Give `prompt.txt` to your model and save its answer to a file (`answer.json`). The prompt tells the model to answer with JSON only; models often add a sentence or a code fence, and Nancy copes with that. The prompt template is `tagging/prompt-v1.md`; Nancy records its hash, so change the template only by adding a new file (`prompt-v2.md`) and passing `--template`.

Then:

```bash
nancy tagging import --doc "Example Product/Privacy Policy" --language en \
    --versions path/to/versions --output answer.json \
    --model "<model name>" --model-version "<version, build or quantisation>" \
    --hosting local --proposals runs/
```

Nancy checks each entry. It keeps those whose tag exists and whose quote is in the text exactly once, computes the offsets, and writes `runs/<run id>.json`. It **lists what it threw away and why**. A high count means the model is quoting loosely: look at it before trusting the rest.

One run per model setting and document. If you run the same model again on the same text, change the `--model-version` (or the model, prompt or day) so the settings differ; `evaluate` counts only the first of two runs with the same settings on the same document and says so.

## 3. Review (Patch 15 step 3)

```bash
nancy tagging review-export --proposals runs/ --out review.csv
```

Open `review.csv` in a spreadsheet (import it as UTF-8). Each row is one proposed tag. For each row, fill in:

| Column | What to put |
|---|---|
| `decision` | `accept`, `reject`, or `correct` (`aceptar`, `rechazar`, `corregir` also work). |
| `corrected_tag` | Only for `correct`: the right tag. |
| `reviewer_role` | `recipient`, `custodian`, `lawyer` or `maintainer`. A role, never a name. |

**Do not edit the other columns.** Nancy compares them with the run and refuses the file if they changed.

Read the passage in its document before deciding. Accept only what you have checked: fluent proposals are right most of the time, and that is the danger. The reviewer for Science's analysis checked all of it, and so should you.

If you find a passage the model missed, add a row at the end: `doc_id`, `text_sha256` of the document, `run_id` = `human`, the `tag`, leave `start` and `end` blank, paste the exact `quote`, `decision` = `accept`, and your `reviewer_role`. Nancy finds the offsets.

Save as CSV. Spanish-locale spreadsheets save with `;` between columns and Nancy reads that.

Then check where you are:

```bash
nancy tagging status --review review.csv --proposals runs/ --versions path/to/versions
```

It lists, per document, how many tags are accepted or corrected, rejected and still awaiting a decision, and which documents are **stale**. It exits 1 on a problem (an edited row, a decision without a role, a quote no longer in the text).

## 4. Publish

```bash
nancy tagging publish --review review.csv --proposals runs/ \
    --versions path/to/versions --out tags.json
```

`tags.json` holds only the tags a person accepted or corrected, on a text that has not changed since. Each tag has its passage, offsets, reviewer roles, and where it came from: the model, version, hosting, prompt hash and definitions hash, or `human`. The file also says whether each document is fully reviewed, whether the Spanish definitions have been reviewed, and, in a `limits` field, what a role does and does not show.

## 5. When a policy changes (Patch 15 step 6)

The collection records a new version of a policy. The tags of the old version are now **stale**: `status` marks the document, `publish` leaves its tags out, and `status --strict` exits 1. The document has to go through steps 2 to 4 again on the new text. The old run files and review rows stay as the record of what was decided about the old text; they do not apply to the new one.

To make this a rule rather than a habit, run `nancy tagging status --strict` where the collection is updated (a scheduled job, or CI): it exits 1 while anything is undecided or stale.

## 6. Measure it (Patch 15 step 4)

```bash
nancy tagging evaluate --gold gold-round1.json --proposals runs/ \
    --versions path/to/versions --out evaluation-run1.md
```

Paste the output into [`docs/tagging-evaluation.md`](../tagging-evaluation.md), **failures included**. See that page for how to read precision, recall and the "thrown away" count. Use one gold file for evaluation (the first, or one you reconcile after comparing both), say which, and do not tune the definitions on it and then report the same numbers as if they were new.

## 7. Growing the collection (Patch 15 step 5)

The collection lives in its own repositories ([Patch 09](../patches/PATCH-09-terms-collection.md)); this repository only reads its versions. To grow it:

1. **Seed from public sources.** List the consumer neurotech products you can find from public sources, and record where each one came from. Do not copy a list you cannot cite.
2. **Ask the Science reporter** whether their product list can be shared. If yes, record the answer and the terms of sharing before using it.
3. **Add Latin American products**, in Spanish where the policy is in Spanish, so the Spanish definitions are tested on real text.
4. For each product write a declaration, as in Patch 09: public pages only, no logins. Check each version holds only the policy text.
5. Tag in batches, newest policies first, with the review above for every batch.

## Rules to keep

- A tag is never published unreviewed, and never on a text it was not reviewed on.
- A model's output is a list of proposals, never a result. Record which model, which version and which prompt every time.
- A tag records what a policy **says**, not whether it is true or lawful. Do not write a finding about a company from a tag alone.
- Nancy refuses to overwrite a run, a review file or a published file. If you need to start again, move the old one aside and keep it.
