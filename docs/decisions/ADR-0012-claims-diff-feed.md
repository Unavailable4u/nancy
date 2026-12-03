<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# ADR-0012: Claims-diff feed

- **Status:** proposed. **Not signed off.**
- **Date:** 2026-12-03
- **Decided by:** maintainer, on review of the Patch 16 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 16 guide](../patches/PATCH-16-claims-diff.md) asks for a feed of meaningful changes to tagged clauses, confirmed by a person, in Spanish and English, with links to exact versions, links to related cases and a correction policy. Its pitfall: implying intent. Patch 15 gives reviewed tags tied to the hash of a text. [Red lines](../security/red-lines.md) 12 and 13 keep network code out of Nancy.

## Decision
1. **History is read with the local `git` program** from a clone a person made. Nancy fetches nothing, and no dependency is added.
2. **Passages are whole sentences.** A tagged span is widened to the sentences or lines it touches, so an exception added after the tagged words is seen. A passage present anywhere in the other version is unchanged. Passages of one tag are paired when at least 40% of their words are common (a drafter's choice, `PAIR_THRESHOLD`).
3. **Nancy says added, removed or changed. A person gives the class.** Softened and strengthened are judgments about meaning.
4. **Both versions need reviewed tags**, or a person's statement that a version has none, so that missing tagging is not read as a removed clause.
5. **Untagged changed sentences are shown to the reviewer and never published.**
6. **A person writes both summaries.** A short word list refuses the obvious ways of giving a reason or judging.
7. **Entries are files written once.** Corrections and retractions are further files. The site is rebuilt from them and is repeatable.
8. **Only public cases are linked, with a source for the connection.** The guide also names cases "in the ledger". Nancy does **not** publish ledger case ids: they are confidential metadata, and printing one beside a company's name could point to a reporter. The maintainer and Kamanau should confirm this departure ([open question 43](../open-questions-for-kamanau.md)).

## Consequences
- Nothing appears without a row that a person marked `publish`.
- The feed shows only what the tagging caught. The reviewer's list of untagged changes is the safety net, and it depends on being read.
- Quoted passages are company text, published with their source; whether that needs any further care is [open question 44](../open-questions-for-kamanau.md).

## What is not done
- No real entry exists: the terms collection (Patch 09) has collected nothing, and no real tags exist yet.
- The site and the correction policy are not hosted anywhere. The policy is published only when the site is.
- The Spanish page text and policy have had no native reader.
- No contact address for error reports has been chosen.
