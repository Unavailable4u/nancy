# Project brief

## One-paragraph description (planning use, not LOI text)

Nancy is a layer that sits on top of existing confidential-reporting software. It adds a bilingual incident taxonomy for mental and biometric privacy harms, a tamper-evident but erasure-compatible case ledger, a protocol for recording and challenging deletion claims, and a public tracker of companies' data terms. The aim is to turn individual cases into evidence of whether remedies were actually delivered and where the law has gaps.

## The gap (as researched)

- Chile has a constitutional neurorights reform and a Supreme Court ruling on brain data, but the follow-through is thin: a deletion order was issued, and we found no public record of anyone verifying it.
- A 2024 audit found 29 of 30 consumer neurotech companies appear to have access to neural data without meaningful limits. It was a one-time snapshot.
- A Science investigation (Nov 2026) analysed 57 company policies and found two companies trained models on user data without saying so in their policies; both changed policies after being asked. This is the kind of change a continuous tracker would capture.
- Kamanau's newest case (Roblox, admitted 24 Nov 2026) asks for certified deletion of a child's facial data. Courts are being asked to order verifiable deletion. Nothing tracks whether it happens.
- OECD's AI incident framework has 29 criteria, no neural-data layer and no remedy-compliance fields.

## Reuse, do not rebuild

| Need | Existing tool | Notes |
|---|---|---|
| Confidential intake, two reporting modes, custodian approval | GlobaLeaks (AGPL-3.0) | Configure. Verify import/export in Patch 01 |
| De-identified case database | Uwazi (MIT) | Candidate. Depends on what Kamanau runs |
| Terms version tracking | Open Terms Archive engine | Our own collection |
| Evidence timestamps | OpenTimestamps, RFC 3161 TSAs | Docs and a small CLI only |
| Regulatory instrument database | Externado Red Iberoamericana database | Link, do not copy |

Checked and dropped: Martus (discontinued), Ushahidi (public mapping), KoboToolbox (field surveys), eyeWitness (atrocity footage; holds the files), SecureDrop (reference only).

## What we build

| # | Feature | Patch |
|---|---|---|
| 1 | Taxonomy v0 (YAML, Spanish and English) | 03 |
| 2 | Crosswalks to OECD, ISO/IEC 25870, Science coding columns, Externado IDs | 11 |
| 3 | Taxonomy compiler (JSON Schema, Uwazi CSV, GlobaLeaks questionnaire, docs) | 05 |
| 4 | Public case seed set (Emotiv, Worldcoin, Roblox) | 04 |
| 5 | Hash-chained case ledger and verifier | 06 |
| 6 | Crypto-shredding | 07 |
| 7 | Deletion-evidence protocol | 08 |
| 8 | Case lifecycle with external steps | 12 |
| 9 | Promotion gate (confidential report to de-identified record) | 13 |
| 10 | Evidence receipt guide and CLI | 14 |
| 11 | Neurotech and biometric terms collection | 09, then scale in 15 |
| 12 | Clause tagging (LLM-assisted, human-verified) | 15 |
| 13 | Claims-diff feed | 16 |
| 14 | Chile regime map | 17 |
| 15 | Aggregates, suppression, gap-report generator | 18 |
| 16 | OECD and ISO export | 19 |
| 17 | Threat model, data-protection design, handover | 02, 20 |

Needs Kamanau's lawyers before any build: rights-request kit, legal-pathway navigator, guardian-mediated route for reports about minors.

## Cut

Our own intake and anonymity layer; SecureDrop integration; a news-scraping scout.

## Scope decision pending

Kamanau's cases cover brain data (Emotiv), iris (Worldcoin) and face (Roblox). Taxonomy v0 is written as **mental and biometric privacy** with neural data as the core axis. If Kamanau prefers neural-only, the change is small in Patch 03, so decide early.
