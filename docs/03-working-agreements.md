# Working agreements

## Patch workflow

1. Read the whole patch doc first.
2. Branch `patch/NN-short-name` from `main`.
3. Do the steps. Commit small, with conventional messages (`feat:`, `fix:`, `docs:`, `test:`, `chore:`).
4. `make check` must pass.
5. Open a PR; tick the acceptance checklist; merge when green.
6. Update `docs/research/verified-facts.md` if you learned a fact.

## Definition of done (every patch)

- Acceptance checklist in the patch doc is fully ticked.
- Tests exist for new behaviour, including at least one failure case.
- Docs updated (README table, patch doc notes, verified-facts if relevant).
- No real data, keys or secrets in the diff.

## Data rules (hard)

- Only synthetic data or public records with a cited source.
- Never write down identifiers of private people or minors, even when they appear in news.
- Keys, ledgers and key stores used for demos are generated fresh and gitignored.

## The AI rule

- The Mozilla LOI text must be yours. An AI assistant may help with design, structure, review and checking, but must not draft your answers.
- For code and docs in this repo, AI help is fine. Note it in the PR ("AI assistance" section) so the history is honest.
- Always run and read what the assistant gives you. If you cannot explain a piece, do not merge it yet.
- Treat assistant claims about law, standards and tools as leads to verify, not facts.

## Legal boundaries

- Nothing in this repo is legal advice.
- Whether crypto-shredding counts as legal deletion, what "certified deletion" means, what evidence a court accepts: all go to Kamanau's lawyers (see `open-questions-for-kamanau.md`).

## Decisions

Anything that changes architecture, license, scope or a security red line gets an ADR using `docs/templates/ADR-template.md`.
