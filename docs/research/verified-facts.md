# Verified facts register

First checked on **30 Nov 2026**; Patch 01 verification sprint run the same day.
Statuses: ✅ checked against a primary source, 🟡 secondary source only, ⚠️ not checked yet, ❌ conflict or correction, ❓ still unknown (reason given).
Update this file whenever you learn something. Details and consequences for later patches are in [`verification-notes.md`](verification-notes.md).

"Read in code" means the GlobaLeaks source (commit `efa0161`, 20 Nov 2026) was read, **not run**. No local instance was started during the sprint.

## Chile

| Claim | Status | Source / note |
|---|---|---|
| Law 21.855 postpones Law 21.719 to **15 Oct 2027** | 🟡 | Promulgated 19 Nov 2026, published 23 Nov 2026 (law-firm and legal-news summaries cite Diario Oficial no. 44.606, CVE 2907953). Congress dispatched it on 17 Nov. The text also raises the Agency's board from three to five members. Open the Diario Oficial PDF yourself to make this ✅ |
| Until 15 Oct 2027 the old Law 19.628 (1999) applies | 🟡 | Follows from the postponement; stated in the same summaries. The Sernac keeps its supervisory role until then (La Tercera opinion piece) |
| Legislative path of the postponement: government bill of 31 Aug 2026, Boletín 18.623-07, Senate approved 28 Oct 2026 | 🟡 | Garrigues note, Emol |
| Neurorights bill, Boletín 13.828-19: current state | ❓ | camara.cl blocked our fetches. What is known: Senate approved it 23–0 (first stage); it is in the Chamber's second stage; a Futuro committee fact sheet dated 1 Aug 2024 had it off the agenda; a Chamber news item of 11 Jun 2025 says the committee agreed to advance it; the Chamber's committee page lists a **committee report on this bill dated 11 May 2026**. Its content (and the "rejected" claim from the Externado database) is not confirmed. **You:** open that report in a normal browser |
| Emotiv ruling date: 9 Aug 2023 | ✅ | Frontiers in Psychology (doi 10.3389/fpsyg.2024.1330439) and other analyses. The Judiciary's own press item is dated 11 Aug 2023 |
| Emotiv case number | ✅ (corrected) | **Rol 105.065-2023**, Supreme Court Third Chamber, per the Poder Judicial's own news item (pjud.cl, 11 Aug 2023). First instance: Court of Appeals of Santiago, Rol 49852-2022, ruling of 24 May 2023. The Frontiers paper's "1.080-2020" does not match the court's page; do not use it. **Patch 04 (30 Nov 2026):** the Supreme Court item (96951) and the Court of Appeals item (93100) were both read again and neither states the first-instance rol; the Supreme Court item and the judgment text name only the ruling of 24 May 2023. Treat 49852-2022 as unconfirmed until it is seen on pjud.cl |
| Emotiv ruling content | ✅ | Per the pjud item: appealed ruling revoked and the protection action granted; ISP and Customs to take measures so that sale, use and data handling of the Insight device comply with the rules; the respondent must delete, "sin más trámite", all stored information about the plaintiff's use of the device |
| Emotiv deletion order was carried out | ❓ | No public verification found. The order covers the plaintiff's data only. Ask Kamanau |
| Worldcoin, case A: Supreme Court, iris of a 17-year-old (caption names private persons; omitted here under the data rules) | 🟡 | Supreme Court Third Chamber, ruling of **6 Jan 2025** (CIPER and BioBioChile, 8 Jan 2025) reversing the Court of Appeals of Santiago. Iris of a 17-year-old scanned without parental consent. Ordered deletion of the World ID and all records within 30 days, and found the company's deletion certificate insufficient proof. **Rol not found.** A Diario Judicial commentary dates the ruling "06/02/2025", which looks like a day/month mix-up against the news reports |
| Worldcoin, case B: *Kamanau y otro / Worldcoin SpA*, Court of Appeals of Valparaíso Rol 1307-2024 | 🟡 | Declared inadmissible 21 Mar 2024 (per the filing's reposición); rejected on the merits 22 Jul 2024 (vLex listing); Diario Constitucional reports the Supreme Court **confirmed**, Rol 32617-2024. Date of the Supreme Court ruling not captured |
| Worldcoin, case C: a further Supreme Court ruling reported 13–17 Feb 2025 (iris of a 17-year-old scanned at a Viña del Mar mall in March 2024; deletion of World ID and all records ordered) | ❌ | Reports disagree on who filed it (a mother's action vs Kamanau and Girardi) and on the rol (Digital Policy Alert lists 18.566-2024). Do not treat B and C as the same case until the rol is confirmed on pjud.cl |
| Roblox case admitted by the Supreme Court's Third Chamber; asks for certified deletion under ISO 27001 and a ban on facial scans of under-14s | 🟡 | One news source (T13, 24 Nov 2026). Filed by Fundación Kamanau and lawyers for a 12-year-old girl scanned on 25 Feb 2026. The article gives **no rol and no ruling date**; admissibility is not a decision on the merits. Confirm with Kamanau or the court |
| Worldcoin case A rol: Diario Constitucional (9 Jan 2025) prints Supreme Court **Rol 18566/2024** and Court of Appeals of Santiago **Rol 1978/2024** for the iris-of-a-17-year-old ruling reported 8–10 Jan 2025 | 🟡 | Found during Patch 03. If right, it fills the "Rol not found" gap in case A, and the Digital Policy Alert's "18.566-2024" noted under case C would belong to case A instead. Confirm both on pjud.cl before coding cases in Patch 04. **Patch 04 (30 Nov 2026):** the Diario Constitucional page text read did not show these numbers, so the case file records no identifiers. Kamanau's own page gives other numbers for a proceeding it describes with the same 30-day reliable-documentation order (Court of Appeals of Valparaíso Rol 1474-2024; Supreme Court Rol 35.760-2024, decided 7 Jan 2025). Whether that is case A, another case, or a mix-up of numbers is unresolved; it is listed in the case file's open questions |
| Roblox: Persona performs the facial age check, and images and video are "deleted immediately after processing" | ✅ (what the company says) | Roblox newsroom page on age checks for chat (Nov 2025; the page shows no explicit date), read 30 Nov 2026. This is the company's own statement, not a checked practice. T13 reports a privacy notice that lets Roblox access ID photos and selfies stored by Persona for training and compliance; the two statements are not reconciled |
| Chilean recurso de protección weighs evidence by sana crítica | ✅ | Supreme Court Auto Acordado published in the Diario Oficial (not re-checked in Patch 01) |
| Bill 18286 would add time-stamping to Law 19.799 (in committee, June 2026) | 🟡 | Chamber news item (not re-checked in Patch 01). **Patch 14 (2 Dec 2026):** a camara.cl headline dated 24 Nov 2026 reads "Cámara aprobó modernización del sistema de firma electrónica". The page failed to load twice, so nothing is known about its content, or whether it is the same bill. Headline only. Ask Kamanau's lawyers (open question 41) |

## Standards and trackers

| Claim | Status | Source / note |
|---|---|---|
| OECD common AI incident reporting framework: 29 criteria, 7 mandatory, CC BY 4.0 | ✅ | OECD paper DSTI/DPC/GPAI(2024)5/FINAL, doi 10.1787/f326d4ac-en |
| OECD harm types are generic; no neural-data or remedy-compliance fields | ✅ | Same paper, Table 2.2 |
| AIID taxonomies (CSETv1, GMF) | 🟡 | CSETv1 field descriptions on incidentdatabase.ai were read (sector, physical-object domain questions, harm distribution basis, tangible-harm assessment, autonomy level). **No neural, mental-privacy or deletion fields seen.** The full annotation-guide PDF was not read |
| ISO/IEC 25870 is still a draft | ✅ | ISO's page shows "Approved Work Item", stage 20.00 (project registered 7 Jul 2025), under development; DIN lists the same. Not published |
| ISO/IEC 25870 status re-checked | ✅ | **Patch 11 (1 Dec 2026):** ISO's page still shows it under development, stage 20.00 |
| OECD framework: the 29 criterion names, which 7 are mandatory, values of criteria 10, 11, 14 and 27 | 🟡 | **Patch 11:** read from an OECD Secretariat slide deck of 9 Feb 2026 on the ETSI document server (headed "Restricted Use"), not from the paper's Table 2.2: the publisher's site refused the fetch. Value definitions not read |
| OECD wording required on an adaptation of its CC BY 4.0 content | ✅ | **Patch 11:** OECD terms and conditions page, read 1 Dec 2026 |
| Science data dictionary: nine columns, for 57 companies | ✅ | **Patch 11:** the reporter's write-up, pulitzercenter.org/node/38219. No dataset link or licence seen |
| Externado database: 33 records over 4 pages, no record ids or permalinks, no licence seen | ✅ | **Patch 11:** read 1 Dec 2026; page metadata last updated 19 Nov 2026. It lists Boletín 13.828-19 as rejected in committee (2026), still unconfirmed from the Chamber |
| ISO/IEC 25870 status and target date | 🟡 | **Patch 19 (5 Dec 2026):** ISO's page, read through a summarising fetch tool, still shows stage 20.00, not published. A [NIST workshop slide](https://www.nist.gov/system/files/documents/2026/05/27/12_MikeGarris_ISO25870.pdf) gives a target publication date of 19 Oct 2027. A search result title read "ISO/IEC CD 25870", which would mean a later stage; not resolved |
| OECD Table 2.2: mandatory criteria are 1, 2, 3, 4, 7, 10 and 11 | 🟡 | **Patch 19 (5 Dec 2026):** the paper's PDF on one.oecd.org, read through a summarising fetch tool. Names came back paraphrased, so they are not checked |
| OECD AIM has no open submission route yet | 🟡 | **Patch 19 (5 Dec 2026):** oecd.ai/en/incidents-methodology says an open submission process is being developed |
| AI Incident Database collaboration contact is info@raicollab.org | 🟡 | **Patch 19 (5 Dec 2026):** incidentdatabase.ai/contact |
| ISO/IEC 25870: 36 data elements, backward compatible with OECD | 🟡 | NIST workshop slide only. The slide describes a working draft |
| ETSI TS 104 158-1 V1.1.1 (Mar 2026), "AI Common Incident Expression (AICIE) Global Framework" exists | 🟡 | New find: ETSI PDF listed in search; its contents were not read. Candidate for the Patch 11 crosswalks |
| Externado Red Iberoamericana database of neuro-regulatory instruments | ✅ | Public web page |
| Peru's data regulation includes neural data in sensitive data | 🟡 | Same database |

## Research on companies

| Claim | Status | Source / note |
|---|---|---|
| Neurorights Foundation audit (Apr 2024): 30 companies, 29 appear to have access to neural data without meaningful limits | ✅ | Report PDF |
| Science investigation (Nov 2026): ~150 consumer neurotech products found, 57 analysed; Emotiv and Interaxon said they trained models on user data; both amended policies after being asked | ✅ | Pulitzer Center write-up by the reporter, 16 Nov 2026 |
| Science coded policies with an LLM first pass plus manual check of all | ✅ | Same write-up |

## Tools

| Claim | Status | Source / note |
|---|---|---|
| Open Terms Archive is decentralised; a collection uses declarations, snapshots and versions repos | ✅ | docs.opentermsarchive.org |
| A neurotech, biometric or Latin American OTA collection already exists | ✅ (none) | opentermsarchive.org/en/collections lists seven collections: User Rights, Generative AI Contrib, Platform Governance Archive, GenAI Governance Archive, France Public Services, Contrib, Demo. None is about neurotech or biometrics, none is Latin American, and no collection lists Spanish. English and French only |
| Open Terms Archive engine licence | ✅ | EUPL-1.2 (engine repo, Digital Public Goods registry). Some collection repos use AGPL-3.0 (for example GenAI-declarations). See `verification-notes.md` on compatibility with ADR-0001 |
| Following the OTA "create a collection" tutorial locally | ❓ | Not run during Patch 01. Do it at the start of Patch 09 |
| Martus: Benetech announced its sunset in 2018 | ✅ | Benetech post |
| eyeWitness hosts footage with LexisNexis | ✅ | IBA press release |
| GlobaLeaks licence | ✅ | `LICENSE` is AGPL-3.0; `REUSE.toml` marks all files as AGPL-3.0-or-later **plus** a "Section 7 additional terms" licence reference; `brand/**` is CC-BY-NC-SA-4.0 |
| GlobaLeaks latest release is 5.0.101 | ✅ | Highest tag by version sort is `v5.0.101`; top of `CHANGELOG` is 5.0.101 (an earlier 5.0.100 was skipped as an internal test) |
| GlobaLeaks 5.0.101 was released on 28 Oct 2026 | ❓ | Date not confirmed: the GitHub API was not reachable and the shallow clone has no tag dates. Repo HEAD is 20 Nov 2026 |
| GlobaLeaks: custom statuses | ✅ | Read in code: `submissionstatus` table (id, tid, label JSON, order) plus sub-statuses; 5.0.101 changelog adds reordering of custom statuses |
| GlobaLeaks: SQLite `secure_delete` | ✅ | Read in code: `PRAGMA secure_delete=ON` in `orm.py` and `db/__init__.py` |
| GlobaLeaks: Spanish interface | ✅ | `client/app/assets/data/i18n/es.json` (620 keys) and `l10n/es.json` (629 keys) exist. Quality not reviewed; needs a native reviewer |
| GlobaLeaks: plain audit-log table without hash linkage | ✅ | Read in code: model `AuditLog` / table `auditlog` (id, tid, date, type, user_id, object_id, data JSON), no hash or chain fields. A cleaning job deletes entries older than 5 years unless the report still exists |
| GlobaLeaks logs status changes per case | ✅ | Read in code: type `update_report_status`, `object_id` = report id, `data` = `{status, substatus}`, plus `user_id` and `date`. Also logged: `update_report_expiration`, `access_report`, `grant_access`, `revoke_access`, `transfer_access`, `upload_file`, `update_redaction`, `delete_report` |
| GlobaLeaks: no webhooks and no API keys | 🟡 | No match for "webhook" anywhere in `backend/`; REST routes show session, token and receipt login only. Based on search, not a full audit |
| GlobaLeaks: anonymous and identified modes with custodian approval | ⚠️ | Not re-checked in Patch 01; needs a running instance |
| GlobaLeaks questionnaire can be imported from JSON | ✅ (read, not run) | The admin Questionnaires page has **Export** (downloads `<name>.json` from `GET api/admin/questionnaires/<id>?multilang=1`) and **Import** (posts the file to `POST api/admin/questionnaires?multilang=1`). The repo has a unit test posting `tests/data/questionnaires/valid.json`. Still to prove on a live instance in Patch 05 |
| Uwazi licence | 🟡 | MIT, per the repository metadata on aggregator sites and the IDB open-source catalogue. Confirm the `LICENSE` file in the repo |
| Uwazi thesaurus import from CSV | ✅ | Current Uwazi docs (docs.uwazi.io). Format in `verification-notes.md` |
| SecureDrop is a reference only; v2 API doc hashes a canonical record form | ⚠️ | Not in Patch 01 scope; check at the start of Patch 06 |
| OpenTimestamps: verification needs a Bitcoin node | ✅ | Re-read in Patch 14 (2 Dec 2026): the client's README (github.com/opentimestamps/opentimestamps-client) says verifying needs a local Bitcoin Core node (a pruned one is fine). Without one, verification means trusting someone else's view of the chain. A third-party Go library can instead verify through an Esplora HTTP endpoint, which means trusting that endpoint |
| OpenTimestamps calendar servers are free to use and rely on donations | ✅ | opentimestamps.org, read 2 Dec 2026. No registration. Be a considerate user |
| `ots stamp` takes a file, not a bare digest; `ots verify` accepts `-d DIGEST` | ✅ | Client 0.8.0, library 0.5.0, checked with `ots stamp --help` and `ots verify --help`, 2 Dec 2026. This is why Nancy stamps a three-line statement *file* for ledger anchors (ADR-0010). A Python library call can stamp a digest, but Nancy does not depend on it |
| OpenTimestamps is self-described alpha | ❌ | **Corrected in Patch 14 (2 Dec 2026).** The client README says OpenTimestamps "is production software that has been in use for many years". The "public alpha" label comes from the 2016 announcement and is out of date. The patch guide's "note its self-described alpha status if still true": it is not |
| RFC 3161 free timestamp authority | 🟡 | FreeTSA.org (read 2 Dec 2026): free; request endpoint `https://freetsa.org/tsr`; certificates at `https://freetsa.org/files/tsa.crt` and `.../cacert.pem`. **Its certificate was replaced in March 2026**: the old `tsa.crt` expired in March 2026, and timestamps from 16 March 2026 are valid until February 2040 (P-384). A verifier must use the current certificate. The site states **no uptime and no legal validity**; its usage policy is at freetsa.org/freetsa.html and was not read in full. A "no logs" sentence sits in its DNS section, so it is unclear whether it covers the time-stamp service. DigiCert publishes a free timestamp URL aimed at code signing. Qualified (eIDAS) timestamps from commercial providers are a separate, paid product |

## Release and disclosure (Patch 20, read 5 December 2026)

| Claim | Status | Note |
|---|---|---|
| GitHub private vulnerability reporting must be switched on per repository by an owner or administrator | ✅ | [GitHub docs](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configure-for-a-repository) |
| It is switched on for this repository | ❓ | Not checked: the drafter could not read the repository's settings or its advisories page |
| A DOI can be reserved on Zenodo before publishing, and is lost if the draft is deleted | ✅ | [Reserve a DOI](https://help.zenodo.org/docs/deposit/describe-records/reserve-doi), [create new upload](https://help.zenodo.org/docs/deposit/create-new-upload/) (search excerpts) |
| An owner can delete a published Zenodo record within 30 days | 🟡 | [Manage records](https://help.zenodo.org/docs/deposit/manage-records) (search excerpt; policy may change) |
| With Zenodo's GitHub integration, `.zenodo.json` takes the place of `CITATION.cff` when both exist | ✅ | [Zenodo help](https://help.zenodo.org/docs/github/describe-software) |

## Not yet researched

- ISO/IEC deletion guidance (a PII-deletion guideline may exist in the ISO/IEC 27555 line; unconfirmed).
- CSET annotation guide in full (PDF).
- Full terms of use of one RFC 3161 authority (FreeTSA CPS, DigiCert policy).
- Rol numbers for the Worldcoin rulings, and Roblox rol and date (pjud.cl case search).
