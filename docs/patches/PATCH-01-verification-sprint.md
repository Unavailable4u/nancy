# PATCH 01: Verification sprint

**Track:** LOI · **Estimate:** 1 day · **Depends on:** 00 · **Branch:** `patch/01-verify`

## Goal
Turn every ⚠️ in `docs/research/verified-facts.md` into ✅, ❌ or "still unknown, here is why". Several design choices depend on the answers.

## Why it matters
Earlier research was done partly without running the tools and with some sites blocking fetches. Building on a wrong assumption (for example that GlobaLeaks can import a questionnaire) wastes days.

## Steps

Work in a scratch folder outside the repo (`~/scratch/nancy-research`). Record results only in the facts register.

### A. GlobaLeaks (read and, if possible, run)
```bash
mkdir -p ~/scratch/nancy-research && cd ~/scratch/nancy-research
git clone --depth 1 https://github.com/globaleaks/globaleaks-whistleblowing-software.git
cd globaleaks-whistleblowing-software
git log -1 --format='%H %cd'; ls
grep -rIl "questionnaire" backend/globaleaks/handlers | head -20
grep -rIn "import\|export" backend/globaleaks/handlers/admin/questionnaire.py | head -30
grep -rIn "secure_delete" backend | head
grep -rIn "audit\|auditlog" backend/globaleaks/models/__init__.py | head
```
Questions to answer:
1. Is there a questionnaire import or export (JSON), in the UI or API? What is the file format? (Export one from a running instance and read it.)
2. Are submission status changes recorded per case in the audit log? In what fields?
3. How does a recipient log in and read a report? Is there any scripted access that would let a promotion tool run as that recipient, and is that appropriate to rely on? (Our design assumes a human promotes the record.)
4. Licence file and latest release tag.
5. Spanish translation present for interface and content? (Quality needs a native reviewer.)

Run it: follow the repository's developer or install docs for a **local test instance only**. Write the exact steps you used in `docs/research/globaleaks-local-setup.md` so patches 05, 12 and 13 can reuse them.

### B. Uwazi
Read the Uwazi docs for thesauri and CSV import. Record: import format, how nested thesaurus groups work, licence.

### C. Open Terms Archive
```bash
npm --version || sudo apt install -y nodejs npm
```
Follow https://docs.opentermsarchive.org/collections/tutorial/create locally. Then browse the OTA organisation on GitHub and the docs collection list: does a neurotech, biometric or Latin American collection exist? Note licence of the engine.

### D. Chile
1. Open the Chamber's page for Boletín 13.828-19 in a normal browser: what is the bill's current state, and what did the committee decide?
2. Find the Emotiv ruling on the judiciary's own site: record the correct Rol number and date.
3. Confirm Law 21.855 in the Diario Oficial (number, publication date, new effective date).
4. Find the Worldcoin Chilean case: court, rol, outcome, date. Save the links.
5. Find the Roblox admissibility ruling or Kamanau's own announcement.

### E. Standards
1. Read the CSET AI harm taxonomy annotation guide referenced in the OECD paper. Note whether it has any neural, mental-privacy or deletion fields.
2. Check whether ISO/IEC 25870 is published or still a draft.

### F. Timestamping
Read the current OpenTimestamps docs and one RFC 3161 free timestamp authority's terms. Note what verification requires and what each costs.

## Deliverables
- Updated `docs/research/verified-facts.md`, with each ⚠️ resolved or explained.
- `docs/research/globaleaks-local-setup.md`.
- A short `docs/research/verification-notes.md` listing surprises and how they change patches 05, 12 and 13.

## Acceptance checklist
- [ ] Every ⚠️ row has a new status and a source or a reason it stays open
- [ ] You know whether GlobaLeaks questionnaire import works (yes, no, how)
- [ ] The Emotiv rol, Law 21.855 and bill status are recorded from primary sources
- [ ] Surprises are written down with their effect on the plan

## Commit and PR
`docs: verification sprint results`.

## Pitfalls
- Some government sites block scripted fetches. Use a normal browser and save a PDF or Wayback link.
- Do not paste whole third-party pages into the repo. Cite and link.

## If you are stuck
Send the patch step, the command, the output. If a source is blocked for you too, say which, and we will find another route.
