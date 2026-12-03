<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Claims-diff feed: how to run it

This guide covers [Patch 16](../patches/PATCH-16-claims-diff.md). The reasons for each rule are in [ADR-0012](../decisions/ADR-0012-claims-diff-feed.md).

**The short version.** Nancy finds tagged passages that differ between two recorded versions of a policy. A person decides each one, classifies it and writes the summary. Nancy then writes two Atom feeds and a static site. It fetches and uploads nothing.

Try it on an invented policy: `NANCY=./target/debug/nancy bash examples/claims_demo.sh site`.

## What you need

- A local clone of the *versions* repository of the terms collection ([Patch 09](../patches/PATCH-09-terms-collection.md)), with its full history, and the public address of that repository.
- `git` installed.
- For **each** of the two versions, the `tags.json` that `nancy tagging publish` wrote while that version was current ([clause tagging](clause-tagging.md)). `publish` leaves older tags out, so keep every file.

## Steps

```bash
nancy claims history --versions-repo ../nancy-terms-versions --doc "Example Product/Privacy Policy"
nancy claims draft --versions-repo ../nancy-terms-versions --doc "Example Product/Privacy Policy" \
    --tags tags-january.json --tags tags-march.json --drafts claims/drafts
nancy claims review-export --drafts claims/drafts --out claims-review.csv
```

`draft` compares the latest version with the one before it; `--from` and `--to` choose others. Each version must be listed as fully reviewed in a tags file. If you have read a version and it has no tagged clause (so no tags file can list it), say so with `--no-tags before` or `--no-tags after`.

Read the "check for a missed tag" list that `draft` prints. It holds sentences that changed without carrying a tag, for example a new sentence that begins "Except". If one matters, add the tag in the tagging review, publish the tags again and draft again into an empty folder.

## Review

Open the CSV and fill, for each row:

| Column | What to put |
|---|---|
| `decision` | `publish` or `reject` (`publicar`, `rechazar`). Blank means not decided. |
| `class` | `added`, `removed`, `softened`, `strengthened` or `reworded_only`. |
| `summary_en`, `summary_es` | One line each: what the text says differently. |
| `case_slug`, `case_source_url` | Only when a source documents a connection to a public case in `cases/public/`. |
| `reviewer_role` | `recipient`, `custodian`, `lawyer` or `maintainer`. |

Do not edit the other columns. Open both cited versions before you decide: the passages are widened to whole sentences, but a heading or a nearby sentence can change what they mean.

**Writing a summary.** Say what changed, not why. Name no motive, no event that "led" to it and no judgment about lawfulness. Prefer "The sentence now states an exception for research partners" to "The company weakened its promise". Nancy refuses a short list of loaded words; passing that check does not show a summary is neutral.

## Publish

```bash
nancy claims approve --review claims-review.csv --drafts claims/drafts \
    --versions-repo ../nancy-terms-versions --versions-url https://github.com/<owner>/nancy-terms-versions \
    --entries claims/entries
nancy claims build --entries claims/entries --out site \
    --site-url https://<where the site is served> --contact mailto:<address for error reports>
```

`approve` reads both versions again and writes one file per entry, all or none. Commit `claims/entries`. `build` writes `index.html`, `index.es.html`, `feed.en.xml`, `feed.es.xml`, `corrections.html` and `correcciones.html`. Upload the folder to any static host. Links to versions use the GitHub form `<url>/blob/<commit>/<path>`; check one after publishing.

## Correct an error

Follow the [correction policy](../claims/correction-policy.en.md) ([Spanish](../claims/correction-policy.es.md)).

```bash
nancy claims correct --entries claims/entries --id <entry id> --role maintainer \
    --note-en "..." --note-es "..." --summary-en "..." --summary-es "..."
nancy claims correct --entries claims/entries --id <entry id> --role lawyer --retract \
    --note-en "..." --note-es "..."
```

Then build and upload again. Never edit a file in `claims/entries`.

## Limits

- A passage found anywhere in the other version counts as unchanged, even if it moved under a heading that changes its scope.
- Sentences are split by a simple rule. Abbreviations or hard-wrapped lines can make a passage longer or shorter than you would choose.
- A renamed document starts a new history.
- The date is the commit's author date: when the collection recorded the text. Check that your collection sets it that way.
- Nancy notices an edit to an entry's cited versions or passages, but not to its summary or class. The history of the folder in version control is the record of that.
- A reviewer role is a label. Nothing shows who did the review.
