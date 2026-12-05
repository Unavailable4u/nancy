# PATCH 09: Neurotech and biometric terms collection

**Track:** LOI (3 to 5 products), Year (scale) · **Estimate:** 1.5 days · **Depends on:** 00, 01 · **Branch:** `patch/09-terms` (in the new terms repos)

> **Status (2026-12-06): not started. Moved from the LOI track to the fellowship plan, quarter 1** ([`../STATUS.md`](../STATUS.md#5-fellowship-plan-proposed), item 3). This guide is unchanged: it is the plan for the work, not a record of work done. Until it is built, `terms/` holds only `.gitkeep`, and Patches 15 and 16 have no real input.

## Goal
A running Open Terms Archive collection that captures versions of privacy policies and terms for a few neurotech and biometric products. This is the only LOI piece that works on real data and carries zero reporter risk.

## Why these products
Start with companies already named in public sources: **Emotiv** and **Interaxon (Muse)**, which told a journalist they trained models on user data and then changed their policies, and **Roblox** and **Persona**, the platform and the verification vendor in Kamanau's newest case. Add one or two more only if time allows.

## Fixed decisions
- A collection uses three Git repositories (declarations, snapshots, versions) per the Open Terms Archive docs. Name them `nancy-terms-declarations`, `nancy-terms-snapshots`, `nancy-terms-versions`. Collection id: `nancy-neurotech`.
- Run the engine locally for the LOI. Server deployment comes later.
- Track public pages only. No logins, no scraping behind authentication.
- Tag clauses later (Patch 15), not now.

## Steps
1. Install Node.js 20 or newer (`sudo apt install -y nodejs npm` may give an older version; if so install from NodeSource or use `nvm`). Check `node --version`.
2. Do the official tutorial first: https://docs.opentermsarchive.org/collections/tutorial/create. The core is:
   ```bash
   mkdir ota-tutorial && cd ota-tutorial
   npm install --save @opentermsarchive/engine
   npx ota track
   ```
   Follow the tutorial's own file layout for `declarations/` and `config/`. Do not skip this; it teaches the declaration format.
3. Read the page on creating a collection and on defining metadata (links in `docs/research/sources.md`). Create the three GitHub repos from the official templates the docs name.
4. For each product, write a declaration JSON in `declarations/`. The format is:
   ```json
   {
     "name": "Example Product",
     "terms": {
       "Privacy Policy": {
         "fetch": "https://example.com/privacy",
         "select": "main"
       }
     }
   }
   ```
   Use the standard terms type names from the docs' terms-types list. Find the right CSS `select` for the policy text so headers and menus are excluded. If a page is rendered by JavaScript, read the docs on the `executeClientScripts` option.
5. Run `npx ota track` and inspect `data/snapshots` and `data/versions`. Check each version contains only the policy text.
6. Record in the collection README: products, URLs, retrieval date, language, and any pages that failed.
7. Add Spanish policy pages where they exist (Chilean or Latin American versions). Note when only an English page exists for a Chilean user.
8. Commit the declarations repo. Schedule tracking (`--schedule`) on your own machine for now, and note the plan for a small server in the year track.
9. Back in the Nancy repo: add `terms/README.md` pointing to the three repos, and `docs/research/terms-collection-notes.md` with problems met.

## Deliverables
Three repos set up, 3 to 5 products declared, at least one snapshot and version each, README.

## Acceptance checklist
- [ ] `npx ota track` produces a clean version for each declared document
- [ ] No declared page requires authentication
- [ ] The collection README lists each product with date and language
- [ ] The Nancy repo points to the collection

## Tests to write
OTA has its own validation. Add a small script in Nancy that checks each declaration file is valid JSON and has a `fetch` URL; run it in CI if the declarations are mirrored in this repo.

## Commit and PR
In the terms repos: `feat: declare first neurotech and biometric services`. In Nancy: `docs: link terms collection`.

## Pitfalls
- Over-broad CSS selectors that capture cookie banners or navigation menus, creating fake "changes".
- Do not claim your collection is the first until you have browsed the list of existing collections (Patch 01).

## If you are stuck
Paste the declaration JSON and the engine output for the failing document.
