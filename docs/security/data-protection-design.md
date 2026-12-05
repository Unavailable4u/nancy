# Data-protection design

- **Status:** draft 0.1 for external review (Patch 02), 2026-11-30.
- **Read with:** [`threat-model.md`](threat-model.md) (threat IDs such as I3 refer to it) and [`red-lines.md`](red-lines.md).
- **Nothing here is legal advice.** Retention values are **proposals**. Kamanau and its lawyers set the real ones (open questions 15 and 18).

## 1. Principles

1. **Commitments, not content.** The ledger holds salted hashes and event metadata. Nancy never stores reports, identities or evidence (red lines 1 and 2).
2. **Store less.** Identifiability is judged when data is processed, so anything stored may become identifying later. Every field must earn its place.
3. **Every item has a destruction path.** If an item cannot be destroyed, say so in the table.
4. **Identity separation stays in the intake tool.** Nancy keeps no link back to it (red line 9).
5. **Shred is the one way records leave Nancy.** The ledger is append-only; individual entries are never edited or removed.

## 2. Roles used in "Who can read"

| Role | Meaning |
|---|---|
| `recipient` | Reads reports in the intake tool. In Nancy, only types taxonomy values into the promotion form |
| `custodian` | Holds the KEK; can run decrypt and shred operations |
| `lawyer` | Reads case documents (orders, attestations, challenge records) |
| `maintainer` | Code and host operations. **Target:** no standing access to keys or payloads |
| `system` | Appends ledger events |
| `auditor` | Outside party running the verifier, under agreement |
| `public`, `counterparty` | Anyone; a company or court that is a party to a case |

**Today one person holds every role.** The "Who can read" column describes the target. Patch 20 wrote down the split ([operations manual](../operations/README.md#who-has-which-role)); it is real only when a host appoints the people.

## 3. Stored items

Classes are those in [`docs/02-architecture.md`](../02-architecture.md): Public, Synthetic, Confidential, Key material.

### A. Nancy core

| Item | Purpose | Class | Where | Retention | How destroyed | Who can read |
|---|---|---|---|---|---|---|
| Ledger entries (`seq`, `ts`, `case_id`, `event_type`, `actor_role`, commitment, hashes) | Tamper-evident record of case events | Confidential (metadata only, no content) | Ledger file on the Nancy host; one copy with a second party | Life of the project. Entries are never edited or removed | At project end, delete the file and every copy. Published or anchored head hashes remain; they are hashes only | `system` appends; `custodian`, `lawyer`; `auditor` under agreement; `public` sees head hash only (proposal, I2) |
| Payload store (ciphertext of promoted records) | The only place record content lives | Confidential | Directory or volume separate from the ledger | Until shredded. Review at case close; shred on a valid withdrawal (section 6) | Shred: destroy key, salt and ciphertext, overwrite where the filesystem allows, append `record_shredded` | Nobody directly. Needs key store and KEK, used by `custodian` operations |
| Key store records (per-record key `K_r` and salt `S_r`, wrapped by the KEK) | Decrypt and commit; destroying them is the deletion | Key material | Key store file outside git, mode 0600 | Same life as its record. Backups: 30 days at most (proposal) | Delete the record; overwrite where possible; purge backups on schedule | `custodian` |
| KEK | Wraps per-record keys | Key material | File mode 0600 outside the repo, **kept apart from every backup of what it protects** (v0). KMS or hardware key is a later upgrade | Until rotated or project end. Old KEKs destroyed after re-wrapping | Secure delete; destroy every copy | `custodian` (two: [key management](../operations/key-management.md)) |
| Nancy's own signing keys, if any | Sign Nancy-authored documents | Key material | Same rules as the KEK | Until rotated | Secure delete; publish revocation | `custodian` |
| Ledger anchors (OpenTimestamps proofs, RFC 3161 tokens, the three-line statements they cover) in `<ledger>.anchors/` (Patch 14) | External evidence that a head existed by a time | Public (a hash of a three-line statement naming a head; the statement holds a position and a hash, no content) | Next to the ledger, **and a copy kept where the ledger's host cannot reach** (otherwise whoever rewrites the ledger can replace them) | Indefinite | **Cannot be recalled from external services.** Only a hash left. The service also saw the requester's internet address | `public` |
| Evidence receipts (`.tsr` or `.ots`) a person keeps for their own files (Patch 14) | A file existed by a time | Public in itself (a hash and a time); **the file it fits is not, and is never given to Nancy** | The person's own machine; Nancy does not store them | The person's choice | Same as anchors: nothing to recall from the service. A short or guessable file can be tested against its hash, so stamp it wrapped with something secret | `public` (the receipt), the file as the person classifies it |
| Promotion form output before encryption | Hands a record from the workstation to Nancy | Confidential | Memory of the promotion tool on the recipient's workstation | Seconds. Never written to disk in plaintext | Process exit; no temp files | `recipient` |

### B. Case documents

All three are stored encrypted in the payload store, with a **salted** commitment in the ledger (threat model P-2).

| Item | Purpose | Class | Where | Retention | How destroyed | Who can read |
|---|---|---|---|---|---|---|
| Deletion orders | What a court or body ordered, scope and deadline | Confidential until shown to be public; court orders may already be public | Payload store; public ones are also cited in `cases/public/` | Until case close, then review | Shred; public copies are outside Nancy | `lawyer`, `custodian` |
| Deletion attestations (include a signatory's name, role and organisation) | A company's signed statement, item by item | Confidential (personal data of a company employee) | Payload store | Until case close, then review | Shred | `lawyer`, `custodian` |
| Challenge records (type, date, role of the person who ran it, result, notes) | Record lawful checks that test an attestation | Confidential | Payload store | Until case close, then review | Shred | `lawyer`, `custodian` |
| Counterparty public keys, fingerprints and the note on how the key was tied to the company | Verify attestations | Key is public; the binding note is Confidential | With the attestation record | Same as the attestation | Shred with the record. The key stays public by nature | `lawyer`, `custodian` |

Staff-written notes in challenge records must not contain anything that could identify a reporter.

### C. Public data

| Item | Purpose | Class | Where | Retention | How destroyed | Who can read |
|---|---|---|---|---|---|---|
| Public case records | Coded public cases with a cited source | Public | `cases/public/` in this repo | Indefinite; corrected on request | Remove in a commit; git history persists, so nothing private may ever be added | `public` |
| Taxonomy and generated schemas | Define the record format | Public | `taxonomy/`, `schemas/` | Indefinite | Not applicable | `public` |
| Terms snapshots and versions | Track public company terms | Public | Open Terms Archive repos (`nancy-terms-snapshots`, `-versions`) | Indefinite | Not applicable. Public pages only, no logins | `public` |
| Terms declarations | Tell the engine what to fetch | Public | `nancy-terms-declarations` | Indefinite | Not applicable | `public` |
| Synthetic data | Tests and demos | Synthetic | `data/synthetic/`, `examples/` | Indefinite | Not applicable | `public` |
| Published outputs (aggregates, consented case studies, gap reports, claims-diff feed) | Findings for the public | Public after review | Release archive | Indefinite | Cannot be recalled once published, which is why publication is gated (red lines 5 and 17) | `public` |

### D. Operational

| Item | Purpose | Class | Where | Retention | How destroyed | Who can read |
|---|---|---|---|---|---|---|
| Application output | Show results to the operator | Must hold no keys, payloads or `case_id` in anything persisted | Terminal only; the CLI writes no log files | Not kept | Not applicable | `maintainer` |
| Host system logs | Operate the host | Confidential (usage metadata) | Nancy host | 30 days (proposal) | Log rotation, then purge | `maintainer` |
| CI logs and artifacts | Show test results | Synthetic only | GitHub Actions | Per repository settings | Delete runs | `public` for a public repo |
| Ledger backups | Recover from loss (D1) | Confidential (metadata) | Second party | Same as the ledger | Delete with the ledger at project end | `custodian`, second party |
| Key store backups | Recover keys | Key material | Away from payload backups and from the KEK | **30 days at most (proposal)**, then purged | Purge. After any restore, replay `record_shredded` events (I6) | `custodian` |
| Payload store backups | Recover content | Confidential, unreadable without keys | Any | Longer is acceptable, because shredding a key makes them unreadable | Delete at project end | `custodian` |
| KEK backups | Recover from loss of the KEK | Key material | Separate custodian, separate place | Until rotated | Destroy with the KEK | Named custodian only |
| Developer machines, scratch folders, AI assistant sessions | Build and design | Synthetic or public only | Anywhere | Not applicable: **no real data may be present** | Not applicable | Whoever has the machine or account |

### E. Outside Nancy

Listed so nobody assumes Nancy controls them.

| Item | Purpose | Class | Where | Retention | How destroyed | Who can read |
|---|---|---|---|---|---|---|
| Reports, identities, evidence | Confidential intake | Confidential | Intake tool (GlobaLeaks) | Set by the intake controller | The intake tool's own deletion, which enables SQLite `secure_delete` (read in code) | `recipient`, custodians of that tool |
| Intake audit log (access, status, deletion events with user and report ids) | Audit the intake tool | Confidential | Intake tool | Purged after five years unless the report still exists (read in code) | Not under Nancy's control | Intake admins |
| Consent to case studies | Show a person agreed | Confidential | Kamanau, not Nancy | Kamanau decides | Kamanau decides | Kamanau |
| Copies of promoted records in an analysis tool such as Uwazi, **if adopted** | Analyst work | Confidential | Wherever it runs | Unknown | **Outside crypto-shredding.** Deletion means deleting in that tool and its backups (open question 22) | Its users |

## 4. Small-count and rare-case rules

Why: identifiability is judged at the time of processing, and a record that looks safe today may not be after the next press story. Counts and percentages both leak. These rules apply at promotion (Patch 13) and at publication (Patch 18). Enforcement is **planned** unless stated, since no code exists yet.

**Counts**

- **SC-1.** No reporter-derived count is published until Patch 18 sets the threshold *k* with Kamanau. Until then, only public-source data and consented case studies are published. The threshold is deliberately not chosen here.
- **SC-2.** Once *k* is set: suppress any cell below *k*, suppress complementary cells so subtraction cannot reveal them, treat a percentage of a suppressed cell as the cell, and check each release against earlier ones (differencing).
- **SC-3.** A record whose combination of quasi-identifying fields (product, harm type, region, period, reporter group, employer-size band, age band) is shared by fewer than *k* promoted records is **flagged**. Promoting it needs a logged override with a second approver. With a handful of records, every record is flagged, so effectively nothing is publishable at first. Say so in every output.

**Rare cases**

- **RC-1. A single named litigant or an already-public case.** If the matter is in a public record, a filing or the press, do not promote the confidential report. Code the case from public sources into `cases/public/` with citations, and add nothing from the report. Anything that matches or extends the public record confirms who the reporter is. If a reporter says they will go to the press or to court, treat the case as public for this purpose.
- **RC-2. A small employer.** Never record an employer name. The smallest employer-size band, and any case where the monitoring system is known to run at one workplace, is always flagged. If sector, region and period single out one workplace, record the sector and country only.
- **RC-3. Small age groups and minors.** Age only as a band, with the bands chosen with Kamanau. No exact age, school, locality or guardian detail. Records about minors are always flagged and always need a second approver. A child's case that is already public follows RC-1.
- **RC-4. Dates.** Year or year-month, never a day (Patch 05 `occurred_period`). The date of promotion is also sensitive (threat model I3): record it no finer than a day, and promote in batches after a delay (proposal; needs ADR-0003).
- **RC-5. Unique timing.** An event that matches a public date (a breach announcement, a policy change, a hearing) is flagged.
- **RC-6. Re-check.** When the public record changes (a new case, a press report, a policy change), the maintainer re-runs the checks over existing promoted records. Do this at every release and whenever a flagged public event occurs.
- **RC-7. Across outputs.** Before publishing a case study, check it against the aggregates already out, and the reverse.
- **RC-8. No free text, no direct identifiers.** Taxonomy values only. Never a name, email, phone, device serial or account id (red lines 1 and 10).

Enforcement: Planned test (Patch 13: risky synthetic records flagged or blocked; Patch 18: suppression and differencing); Review (RC-1, RC-6, and the external re-identification attempt in Patch 18); Policy only for RC-6's schedule.

## 5. Destruction

**Shredding one record.** Destroy `K_r`, `S_r` and the ciphertext; overwrite where the filesystem allows (limited on SSDs and journaling filesystems; documented in [`shredding-limits.md`](shredding-limits.md)); append `record_shredded`. The chain still verifies because entries never contained content. Without `S_r`, the commitment cannot be brute-forced.

**After a restore.** Replay every `record_shredded` event in the ledger and destroy those records again. A backup must never bring back what the ledger says is gone.

**At project end** (the [destruction schedule](../operations/project-end.md), Patch 20; periods are proposals): shred all records, destroy the KEK and every key backup, then delete the ledger and its copies. Published head hashes, anchors, public repos and release archives remain, and contain no case content.

## 6. A reporter asks for their record to be removed

Nancy cannot find a reporter's record, because it holds no identity and no link to the intake tool (red line 9). That is a problem if promoted records count as personal data (open question 18) and if reporters expect to withdraw.

**Proposal (not decided):** at promotion, generate a random withdrawal token. The recipient hands it to the reporter through the intake tool's own channel. Nancy stores only a **salted hash** of the token with the record id. A reporter who presents the token to a custodian causes the record to be shredded. Nancy never learns who they are.

Open points: what the law requires (Q18, Q21), how to avoid the token becoming a linking identifier (it must be random and used once), and how this meets a legal hold (Q17).

## 7. What this design does not do

- It does not protect anything outside Nancy: the intake tool, recipients' machines, exports, screenshots, analysis tools.
- It does not make shredding legal deletion (Q7).
- It does not stop whoever holds both the host and the KEK from reading what is not yet shredded.
- It does not hide that a case exists or when its events happened from anyone who gets the ledger (I2).
- It does not make a small dataset anonymous. The rules in section 4 reduce the risk and mostly prevent publication.
