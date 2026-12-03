# Verification notes (Patch 01)

Surprises found during the sprint and what they change. The facts themselves are in [`verified-facts.md`](verified-facts.md). Sources are in [`sources.md`](sources.md).

## What is still open, and who can close it

| Item | What is needed |
|---|---|
| GlobaLeaks was read, never run | Run the steps in [`globaleaks-local-setup.md`](globaleaks-local-setup.md) |
| Boletín 13.828-19 state | Open the Futuro committee's report of 11 May 2026 on camara.cl in a normal browser (the site blocks scripted fetches) |
| Law 21.855 primary text | Open the Diario Oficial of 23 Nov 2026 (edition 44.606, CVE 2907953) and save a PDF |
| Worldcoin and Roblox rol numbers and dates | pjud.cl case search; confirm whether Worldcoin cases B and C are the same case |
| Emotiv deletion carried out; Roblox status | Ask Kamanau |
| OTA tutorial, CSET annotation guide PDF, a TSA's full terms | Not done in Patch 01. Patch 14 read FreeTSA's front page but not its full usage policy (freetsa.org/freetsa.html) |
| Bill 18286 / the electronic-signature modernisation approved by the Chamber (headline of 24 Nov 2026) | Open the camara.cl item in a normal browser and read the text; the scripted fetch failed twice in Patch 14 |

## Surprises and their effect

### 1. GlobaLeaks questionnaire import and export exist (Patches 05)
The admin UI has Export and Import buttons for questionnaires, backed by the multilingual JSON endpoints, and the repo ships a test posting a valid questionnaire file. So Patch 05 output 4 is plausible, not speculative. The input shape is small: an `id`, a `name` and a `steps` list, with multilingual labels. **Effect:** keep the Patch 05 half-day timebox, but start from an export of the default questionnaire rather than guessing the format. Generate our own questionnaire from the taxonomy; do not vendor GlobaLeaks' `default.json` (see item 4). Still unproven until it is imported on a live instance.

### 2. Status changes are logged per case, but not tamper-evidently (Patch 12)
Every status change writes an `auditlog` row with type `update_report_status`, the report id, the acting user id, a timestamp and `{status, substatus}`. Status and sub-status ids are UUIDs backed by a `submissionstatus` table with labels; the code also uses the built-in `opened` and `closed` values. The table has no hash linkage, an administrator with database access could edit it, and a job purges entries after 5 years unless the report still exists. **Effect on Patch 12:**
- The drift report can compare ledger events against `auditlog` rows, but must map status UUIDs to taxonomy `remedy_status` names through the status export.
- Treat GlobaLeaks as a convenience source, not evidence: the ledger stays the source of truth for external steps and for anything that must be provable.
- Only reachable through the admin interface or API; plan the export step with the administrator role in mind.

### 3. No scripted access for recipients; the manual gate stands (Patch 13)
Only session, token and receipt logins were found; no API keys and no webhooks. Reports are read by a logged-in human recipient. The GlobaLeaks docs describe end-to-end encryption between users and the platform (not verified in code here). **Effect on Patch 13:** the "no API pull" decision is confirmed. The gate is a manual form, and a script would have to hold a recipient's credentials, which Nancy should not do.

### 4. GlobaLeaks' licence has extra terms (Patches 00, 05)
`REUSE.toml` marks everything as AGPL-3.0-or-later **plus** a "Section 7 additional terms" licence, and `brand/**` is CC-BY-NC-SA-4.0. Nancy's code is AGPL-3.0-or-later (ADR-0001), which is compatible in spirit, but the additional terms bind GlobaLeaks derivatives and the brand assets are non-commercial. **Effect:** do not copy GlobaLeaks code, translations or brand assets into the repo without reading the additional-terms file first. Using the unmodified software as a tool, and generating our own questionnaire JSON, is the intended route. Spanish strings from `es.json` should not be copied into taxonomy labels.

### 5. Open Terms Archive: none of our topics exist yet, and the engine licence is EUPL (Patch 09, ADR-0001)
No existing collection covers neurotech, biometrics or Latin America, and none lists Spanish, so Patch 09 creates a first of its kind. The engine is EUPL-1.2. The EUPL's own appendix lists AGPL-3.0 among its compatible licences, so using the engine unmodified as a tool is fine and linking to it from AGPL code is not expected to be a problem; copying engine code needs a proper check (this is not legal advice). The GenAI collection (maintained by a Sciences Po law clinic) is under AGPL-3.0, which matches Nancy. **Effect:** note in the Patch 09 README that declarations will be AGPL/CC-BY as decided in ADR-0001, and check whether the engine handles Spanish-language declarations when you run the tutorial.

### 6. Chile's data-protection law now starts on 15 Oct 2027 (docs, Patches 02, 17)
Law 21.855 (published 23 Nov 2026) moved Law 21.719's start from 1 Dec 2026 to 15 Oct 2027 and enlarged the Agency's board. Until then the 1999 law applies. **Effect:** any text that says the new regime starts in December 2026 is wrong. A search of the current docs found no such statement, so nothing needs correcting now. Patch 17's regime map already plans for "its postponement law"; record Law 21.855 there with the date above, and keep the "until 15 Oct 2027 the old law applies" row marked 🟡 until the Diario Oficial text is read.

### 7. Emotiv rol is 105.065-2023, not 1.080-2020 (Patch 04)
The Judiciary's own news item gives Rol 105.065-2023, Third Chamber, with first instance Court of Appeals of Santiago Rol 49852-2022 (ruling of 24 May 2023). The Frontiers paper's rol does not match. **Effect on Patch 04:** use the court's rol and cite the pjud item. The order was to delete the plaintiff's data and to have ISP and Customs review the device; whether deletion happened is not publicly documented.

### 8. The Worldcoin story is three rulings, and one is about deletion evidence (Patches 04, 08)
There are at least three decisions: a Supreme Court ruling of 6 Jan 2025 (Lagos Gerding), a Valparaíso case brought by Kamanau that was rejected and confirmed on appeal (Rol 1307-2024 and Rol 32617-2024), and a further Supreme Court ruling reported in Feb 2025. In the January ruling the Supreme Court found the company's deletion certificate insufficient and required reliable documentation of effective deletion. The Roblox claim now asks for deletion "certified under ISO 27001". **Effect:** Patch 04 should code these as separate cases, and Patch 08 (deletion-evidence protocol) has a real court standard to design against: a company's own certificate was not enough. This is the gap between an order and verified remedy that Nancy exists to fill.

### 9. ISO/IEC 25870 is not published; ETSI has published something similar (Patches 05, 11)
ISO/IEC 25870 is still an approved work item, so do not claim alignment with it, only with the OECD framework. ETSI TS 104 158-1 (March 2026), an "AI Common Incident Expression" framework, appears to be published; it was not read. **Effect:** add it to the Patch 11 crosswalk candidates after someone reads it.

### 10. Timestamping choice depends on who verifies (Patch 06, ADR-0003)
OpenTimestamps proofs are free and need no account, but verifying them without trusting a third party needs a Bitcoin node (pruned is fine), or trust in an explorer. An RFC 3161 token needs only the authority's certificate chain, which is easier for an outside auditor, but depends on the authority existing and being trusted; free services give no guarantees. **Effect:** when finalising ADR-0003, decide the auditor's verification burden first. Using both is possible, with RFC 3161 as the easy check and OpenTimestamps as the independent anchor.

**Update (Patch 14, 2 Dec 2026).** Chosen: both are supported, and Nancy checks neither signature itself. Nancy stays offline (red lines 12 and 13), so a person or a job does the sending (`curl` for a time-stamp authority, `ots` for OpenTimestamps). Signature checks are handed to `openssl ts -verify` (`--ca-file`) and, for OpenTimestamps, to `ots verify` against a Bitcoin node. See [ADR-0010](../decisions/ADR-0010-evidence-receipts-and-anchoring.md). Two things found: the client's "alpha" label is out of date (see the register), and `ots stamp` cannot take a bare digest, so ledger anchors stamp a small statement file.

### 11. Uwazi thesaurus CSV format (Patch 05 output 3)
From the current Uwazi docs: comma or semicolon delimited; the first row names the languages, one column per language, using the full language name (for example English, Spanish); each row is one term with one value per language; a child term is a row where **every** cell starts with a hyphen, directly under its parent; the first data row cannot be a child; nesting is one level only; empty cells and values such as `null`, `N/A`, `undefined` are skipped; matching of existing values is case-insensitive and merges into existing groups. The older Uwazi wiki page describes a flat format only; the current docs and the project's own test cases support the hyphen nesting. **Effect:** the taxonomy compiler can emit one CSV per axis with one level of grouping at most. Prove it on a test Uwazi instance in Patch 05.
