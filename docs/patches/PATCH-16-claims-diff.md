# PATCH 16: Claims-diff feed

**Track:** Year · **Estimate:** 3 days · **Depends on:** 09, 15 · **Branch:** `patch/16-diff`

## Goal
Publish a feed of meaningful changes: when a tracked policy changes a tagged clause (anonymisation claims, model training, deletion, sale, law enforcement access).

## Steps
1. Read changes from the versions repo; diff at clause level using the tags from Patch 15.
2. Classify each change: added, removed, softened, strengthened, reworded only. Humans confirm before publication.
3. Publish a static site or Atom feed with date, product, clause tag, short neutral summary and a link to the exact versions. Language: Spanish and English.
4. Link a change to any related case in the ledger or public cases when there is a documented connection (for example a policy changed after a journalist's questions).
5. Add a correction policy: how errors are fixed and noted publicly.

## Acceptance checklist
- [ ] No change published without human review
- [ ] Summaries are neutral and cite exact versions
- [ ] Correction policy is published

## Pitfalls
Implying intent. Say what changed, not why.
