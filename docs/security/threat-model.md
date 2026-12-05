# Threat model

- **Status:** draft 0.1 for external review (Patch 02), 2026-11-30. Nobody outside the project has read it yet; see [`review-log.md`](review-log.md).
- **Scope:** the Nancy layer and its edges with the intake tool, companies, courts and the public. It is not a model of GlobaLeaks itself.
- **Companions:** [`data-protection-design.md`](data-protection-design.md) (what is stored, for how long, how destroyed) and [`red-lines.md`](red-lines.md) (what Nancy must never do).

## Read this first

**State of the code.** The ledger, crypto-shredding, the promotion gate, the lifecycle, anchoring, aggregates and the export exist. The deletion-evidence protocol (Patch 08) is a design in `docs/patches/`, not code. Some entries below still read as they did when written (Patch 02) and say "planned" where a later patch has built the check; the [README](../../README.md#what-exists-now-and-what-is-planned) table says what exists. **No independent review has taken place** ([brief](independent-review.md)). Every "enforcement" note below uses the status words in the table at the end of this section, and "planned" means the check does not exist yet.

**The six things a reviewer should know:**

1. The ledger is **tamper-evident, not tamper-proof**. Deleting its tail, or rewriting the whole chain, passes verification until heads are anchored outside the host. Patch 14 provides the anchoring; it only helps once the job runs, and only if the anchors are checked against the authority's certificate or kept elsewhere. (T2)
2. Anyone who can see both the intake tool's audit log and the Nancy ledger may be able to link a promoted record to a report by **timing alone**, even though Nancy stores no identity. This is the most serious open design issue. (I3)
3. **Crypto-shredding stops at the edges of Nancy**: backups, copies, exports, and any tool the records are loaded into. Whether it counts as deletion in law is unanswered. (I6, section 6)
4. **Small datasets cannot be anonymised by thresholds.** At launch, expect to publish no reporter-derived counts at all. (I1)
5. A valid attestation signature proves someone holds a key, **not who they are**. "Attested" is never "verified". (S1)
6. Nancy's identity protection is **inherited from the intake tool**, whose code we have read but not run. (Assumptions AS1, AS2)

**Reading order for ten minutes:** section 3 (diagram), section 4 (threats, skim the bold lines), section 6, section 9; then `red-lines.md`; then the tables in `data-protection-design.md`.

**Enforcement status words** (also used in `red-lines.md`):

| Word | Meaning |
|---|---|
| **Active** | A check exists in the repo today. Where it is partial, the note says how. |
| **Planned test** | A named patch is meant to add an automated test. It does not exist yet. |
| **Review** | A named human checkpoint (PR checklist, patch acceptance, the Patch 20 independent review). |
| **Policy only** | Nothing checks it. It depends on people behaving. |

Likelihood and impact (H, M, L) are the author's judgement and are meant to be challenged.

## 1. Scope and assets

| ID | Asset | Where it lives | Why it matters |
|---|---|---|---|
| A1 | Reporter identity | Intake tool only | Retaliation, loss of trust, physical risk |
| A2 | Report content and evidence files | Intake tool or the owner's storage only | Same |
| A3 | Promoted de-identified records | Nancy payload store, encrypted | Identifiability is judged when data is processed, so a record that looks safe today can become identifying later |
| A4 | Ledger integrity, and ledger metadata | Ledger file | Proof of remedy steps; the metadata itself shows that a case exists, its route and its timing |
| A5 | Key material (KEK, per-record keys and salts, signing keys) | Key store and KEK file | Decrypts A3; destroying it is the deletion mechanism |
| A6 | Accuracy of public claims (terms collection, public cases, gap reports) | Public repos and outputs | A wrong claim treats a company unfairly and costs Kamanau credibility |
| A7 | Kamanau's litigation strategy | Inferable from A4 | A company could pre-empt filings or timing |
| A8 | Personal data of non-reporters | Signatory names in attestations; people named in public coverage | They are people too, and not parties to this project |

## 2. Actors

| Actor | What they can do | Trust |
|---|---|---|
| Reporters | Submit through the intake tool | Three proposed groups, below |
| Kamanau staff and lawyers | Read reports, promote records, hold roles in the ledger | Legitimate, but accounts get phished and people make mistakes |
| Nancy maintainers | Change code, run the host | Today **one person holds every role**: a single point of compromise and failure until Patch 20 |
| Reported companies | Have lawyers and resources; may try to identify reporters, discredit data, force disclosure, or send false or incomplete attestations | Adversary |
| Opportunistic attackers | Phishing, ransomware, scanning, supply-chain attacks | Adversary |
| Courts and state compulsion | Lawful orders to custodians and hosts | Not an attack, but it shapes what we can promise (section 6) |
| Hosting and backup providers | See ciphertext and metadata; can be compelled | Semi-trusted |
| Readers of our outputs (journalists, researchers) | Combine our outputs with other sources | Not hostile; linkage still happens |

**Reporter groups** (proposed in [`README.md`](README.md); to be confirmed with Kamanau, open question 2):

| Group | Specific risk |
|---|---|
| 1. Affected consumers | A rare device, platform and harm combination can single out one person |
| 2. Monitored workers | The employer is the adversary, knows who was monitored, and may retaliate; small employers make workers easy to find |
| 3. Guardians reporting for minors | A child's data, often already in a public case; any extra detail confirms identity |

Company insiders are deferred until Kamanau asks for them. They carry different risks.

## 3. Data flow and trust boundaries

```
 Reporter ──[TB1]──► GlobaLeaks intake (separate deployment, not Nancy)
                         │  a human recipient decrypts and reads
                         ▼
              ┌─────────────────────────────┐
              │ Recipient's workstation     │  [TB2a] report plaintext exists here
              │ promotion form (Patch 13)   │
              └─────────────┬───────────────┘
                            │ [TB2b] taxonomy values and coarse dates only, no free text
                            ▼
 ┌─────────────────────────────── Nancy host ───────────────────────────────┐
 │ promotion gate ──► ledger (commitments + metadata)                       │
 │                └──► payload store (ciphertext) ◄─[TB4]─► key store ◄─ KEK │
 │ deletion-evidence module (orders, attestations, clock)                   │
 └──────┬────────────────────────┬──────────────────────┬───────────────────┘
        │ [TB3]                  │ [TB5a]               │ [TB5b]
        ▼                        ▼                      ▼
 public outputs          companies and courts       timestamp services
 (aggregates >= k,       (orders go out by a        (head hash only)
  consented case          human; attestations
  studies, public         come in as untrusted
  cases, terms)           input)
        ▲
        │ public sources only (court records, laws, company terms)
 [TB6] maintainers, CI and developer machines: code and synthetic data only
```

| Boundary | What crosses | Rule |
|---|---|---|
| TB1 Reporter to intake | Report, identity, evidence | Owned by the intake tool. Nancy never sees it. |
| TB2a Recipient's workstation | Report plaintext | Outside Nancy's control. The promotion tool never reads reports. |
| TB2b Workstation to Nancy | Values chosen by a human | No automatic export, no scheduled job, no API pull. Patch 01 found no scripted access for recipients, so a script would have to hold a recipient's credentials. |
| TB3 Nancy to public | Aggregates above a threshold, public-source data, consented case studies | Threshold set in Patch 18. |
| TB4 Processes to keys and payloads | Ciphertext, wrapped keys, KEK | KEK is never stored or backed up with what it protects. |
| TB5a Nancy and companies or courts | Orders out, attestations in | Outbound only by a human, by lawful channels. Inbound is untrusted until validated. |
| TB5b Nancy to timestamp services | A hash of a ledger head | Nothing else leaves. |
| TB6 Maintainers and CI to the repo | Code and synthetic data | No real data, keys or secrets, ever. |

**Assumptions** (each needs checking before anyone relies on it):

- **AS1.** The intake tool encrypts reports to recipients and keeps identity separate. This is documented by GlobaLeaks, **not verified**: the code was read, an instance was never run ([`verified-facts.md`](../research/verified-facts.md)).
- **AS2.** Anonymous and identified modes with custodian approval exist as described. **Not checked**; marked ⚠️ in the facts register.
- **AS3.** Recipients and custodians act in good faith. Compromise is modelled (I7, I8); coercion is only partly addressed.
- **AS4.** SHA-256, AES-256-GCM and Ed25519 from maintained RustCrypto crates behave as specified (ADR-0005). No home-made cryptography.

## 4. Threats

Format: **ID, threat** (who) · impact · likelihood. Then mitigation, residual risk, and the enforcement step.

### Spoofing

**S1. Forged or misattributed attestation** (a company impersonator, an opportunist, or a company disowning its own) · H · M
- *Mitigation:* Ed25519 verification, signer key fingerprint recorded, attestation checked against every scope item of the order (Patch 08). Recorded as "attested", never "verified". The key-to-company binding is made outside Nancy through a documented lawful channel (a court filing, a company letter) and noted per attestation.
- *Residual:* a valid signature proves control of a key, not the signer's identity. The binding is a human judgement. Medium.
- *Enforcement:* Planned test (Patch 08: forged example fails); Review (binding recorded per attestation).

**S2. Fake or coordinated reports poisoning a small dataset** (a company, an opportunist) · M · M
- *Mitigation:* nothing reaches Nancy except by a human promoting it. Outputs state that records are self-reported and not representative (Patch 18). Flooding the intake is the intake tool's problem (D2).
- *Residual:* a determined actor can skew a tiny dataset. Medium.
- *Enforcement:* Review (promotion checklist, Patch 13; report limits section, Patch 18).

**S3. Wrong data entering public claims** (a tracked page that serves bots different content, a mirror, or our own fetch error) · M · L
- *Mitigation:* Open Terms Archive keeps snapshots and versions in git, so changes are visible. Public cases cite primary sources. Tags are human-verified before publication (Patches 15, 16).
- *Residual:* a page can lie to our fetcher. Low to medium.
- *Enforcement:* Review; Policy only.

### Tampering

**T1. Ledger entries edited, deleted, reordered or duplicated** (insider, attacker with write access) · H · M
- *Mitigation:* hash chain with domain-separated SHA-256; verifier checks contiguous `seq`, links, recomputed hashes and timestamp order; appends are refused if the last entry fails verification (Patch 06).
- *Residual:* low for detection. An attacker with write access can still *append* (see R1).
- *Enforcement:* Planned test (Patch 06 tamper tests: byte change, middle deletion, reorder, duplicate).

**T2. Truncation, rollback or full rewrite of the chain** (an insider, or a company's lawyer arguing the log is incomplete) · H · M
- *Mitigation:* anchor ledger heads externally (`nancy ledger anchor`, an RFC 3161 token or an OpenTimestamps proof) and check that every anchored entry is still in the chain (`nancy ledger verify`, Patch 14). The anchors folder lives next to the ledger, so also use `--ca-file` and keep a copy of the folder where the host cannot reach it (`--anchors`).
- *Residual:* **High until anchoring is in routine use.** Truncation passes verification by design in Patch 06, and an attacker who recomputes every hash passes too. With a routine job: low to medium, and only as fresh as the last anchor. An attacker who can replace the ledger **and** the anchors folder passes a bare verify (with a note). With `--ca-file` the check now needs at least one time-stamp signature to verify (Patch 20 closed two ways it passed without one, [pre-review R-01 and R-02](pre-review-2026-12-05.md)); a genuine older token with a ledger cut to match it is still caught only by a newer anchor kept elsewhere (`--anchors`). An OpenTimestamps proof is read for shape only; the Bitcoin check is `ots verify` on a machine with a node.
- *Enforcement:* Active (Patch 06 pins the limit; Patch 14: `tests/ledger_anchor.rs` cuts, rewrites and swaps a ledger behind an anchor and expects exit 1, and shows the folder-deleted case that passes with a note; `examples/anchor_demo.sh`).

**T3. Rewriting public history or merging a malicious change** (taxonomy, public cases, terms versions, code) · M · L
- *Mitigation:* PR review, tagged releases archived with a DOI (Patch 20). Patch 00 makes branch protection optional; this model recommends requiring it.
- *Residual:* medium while one person holds all rights.
- *Enforcement:* Review; Policy only for branch protection until it is switched on.

**T4. Compromised dependency, build or CI** (an opportunist) · H · L to M
- *Mitigation:* `Cargo.lock` committed and `--locked` in CI; `unsafe_code` forbidden; crypto only from maintained crates; CI holds no secrets because it only sees synthetic data. No advisory or licence scan runs in CI yet (recommended, section 8).
- *Residual:* medium.
- *Enforcement:* Active (partial: lockfile, `--locked`, `unsafe_code = "forbid"`); Policy only for the rest.

### Repudiation

**R1. Appends are not attributable** (an insider or compromised account; staff later deny a decision) · M · M
- *Mitigation:* `actor_role` in the ledger is a label, not an authenticated identity: anyone with write access can append as any role. Controls today are file permissions and host access logs, promotion approval by role with a second approver, and signatures on external documents. Per-entry signatures are **not** part of ledger v1; raise them in ADR-0003.
- *Residual:* medium to high.
- *Enforcement:* Policy only (access control); Review (ADR-0003 decision).

**R2. A company denies sending an attestation, or disputes its date** · M · M
- *Mitigation:* signed attestation plus a salted commitment in the ledger. Ledger timestamps are self-asserted; only an anchored head gives an external "existed by" bound (Patch 14), and a receipt for a file gives the same for that file.
- *Residual:* medium until anchoring is routine. A receipt shows a file existed by a time, not that it is true or who made it, and its weight in a recurso de protección is an open question for Kamanau's lawyers.
- *Enforcement:* Receipts: Active (Patch 14: a receipt verifies for the original file and fails for a modified one, `tests/receipt_cli.rs`). Signature round trip: planned (Patch 08).

### Information disclosure

**I1. Re-identification from small counts and rare combinations** (a company, an employer, a family member, a journalist) · H · **H at launch**
- *Mitigation:* no free text; coarse dates; risk checklist at promotion; threshold with complementary suppression and a differencing check; and **until the threshold is set, no reporter-derived count is published.** Rules in [`data-protection-design.md`](data-protection-design.md) section 4.
- *Residual:* high while the dataset is small. Thresholds do not make a tiny dataset anonymous.
- *Enforcement:* Planned test (Patch 13 flags risky synthetic cases; Patch 18 suppression and differencing tests); Review (external re-identification attempt, Patch 18).

**I2. Ledger metadata reveals case existence, route and timing** (anyone who obtains the file: insider, host, backup thief, a court, an auditor) · M · M
- *Mitigation:* treat the whole ledger as confidential; publish head hashes only; give the file to auditors under agreement; per-case random ids. The Patch 06 `head` command also prints `seq`, which discloses total activity. Whether to publish `seq` is an ADR-0003 decision.
- *Residual:* medium.
- *Enforcement:* Policy only; Review (ADR-0003).

**I3. Timing correlation between the intake tool and the ledger** (an admin or insider who sees both logs; an order that reaches both) · **H** (identity) · M, higher in a small organisation where the same people run both
- *Background:* GlobaLeaks logs report access and status changes with user id, report id and time (read in code, not run). A `promoted` ledger entry stamped to the second, close to an access event, lets anyone holding both logs link a promoted record to a report and so to a reporter.
- *Mitigation (proposal):* record `promoted` at day granularity or coarser, promote in batches after a delay, never record a report id, and forbid joining the two logs. This conflicts with Patch 06's fixed second-level `ts`, so it needs a decision in ADR-0003 and Patch 13.
- *Residual:* **high for a small organisation.** Delay and batching reduce the risk; they cannot remove it.
- *Enforcement:* Policy only today; Review (ADR-0003, Patch 13).

**I4. Linking identifiers and linking tables** (an insider; an order that reaches Nancy) · H · L if followed
- *Mitigation:* no intake-tool id, receipt or user id is stored in any form, hashed or not, and `case_id` is random (red line 9). Patch 12's drift report needs to compare ledger state with intake statuses and pushes toward a case-to-report mapping. It should compare counts per status over time, or keep any mapping inside the intake tool under the custodian's control, never in Nancy.
- *Residual:* low if Patch 12 follows this.
- *Enforcement:* Planned test (Patch 06: `case_id` can only be built from a random source); Review (Patch 12 design).

**I5. Key and plaintext leakage** (logs, error text, crash dumps, swap, test output, commits, backups) · H · M
- *Mitigation:* `zeroize` key types, no `Debug` or `Display` on key and payload types, redacted errors, KEK in a mode-0600 file outside the repo, key-material patterns in `.gitignore`, a `detect-private-key` hook.
- *Residual:* the v0 KEK is a plain file, so anyone who gets the host and the file reads everything not yet shredded. Memory wiping reduces exposure; it does not remove it.
- *Enforcement:* Active (partial: `.gitignore` patterns and the tracked-file check, which since Patch 07 also cover `*.kek`, `*.enc`, `*.shredded`, `keystore.meta`, `payloads.meta` and `payloads/`; the hook runs only on machines where `pre-commit` is installed and not in CI; key types have no `Debug` or `Display`; tests check that errors and CLI output contain no key bytes); Review.

**I6. Backups and copies defeat shredding** (backup operator, attacker, restore mistakes) · H · M
- *Mitigation:* key store backups are short-lived and purged; the KEK is never in the same backup set as the ciphertext or key store; payload backups are unreadable without keys. **After any restore, replay every `record_shredded` event from the ledger and destroy those records again**: the ledger doubles as the shred log.
- *Residual:* medium. SSD wear-levelling, journaling filesystems, exports and screenshots are not covered.
- *Enforcement:* Active (partial: `read_payload` refuses a record the ledger says was shredded and `nancy shred replay` destroys again what a restore put back, both tested in `tests/shred_lifecycle.rs`; since Patch 20 `nancy shred rotate-kek` lets the KEK be replaced, `tests/kek_rotation.rs`; limits are in `docs/security/shredding-limits.md`; nothing reaches a backup that nobody restores); Review ([restore drill](../operations/backups-and-restore.md#restore-drill), not yet done by a host).

**I7. Insider misuse or coercion of a custodian** · H · M
- *Mitigation:* role separation, two-person rule for promotion, no standing maintainer access to payloads or keys (target state), access logged.
- *Residual:* medium to high today, because one person holds every role.
- *Enforcement:* Policy only; Review (the key-custody split is written in the [operations manual](../operations/README.md#who-has-which-role); no second custodian has been appointed).

**I8. Compromised recipient workstation while reading reports** (malware, screenshots, clipboard, browser history, swap; outside Nancy) · H · M
- *Mitigation:* the promotion tool never touches the report and takes typed taxonomy values only; guidance to use a dedicated profile or device; the tool writes no plaintext temp files.
- *Residual:* high and outside our control.
- *Enforcement:* Policy only; Planned test (Patch 13: no plaintext temp file left).

**I9. Leaks through process and outputs** (real data in the repo, CI, a demo, a screenshot or an issue; case studies without consent; prompts to AI services; crash or telemetry reports) · H · M
- *Mitigation:* red lines 6 and 12; PR template data-safety boxes; synthetic-only demos; consent records held outside Nancy; the CLI has no network code today and must not gain code that sends data out.
- *Residual:* medium.
- *Enforcement:* Review (PR template); Policy only.

**I10. Personal data of non-reporters** (attestation signatories, people named in public coverage) · M · M
- *Mitigation:* public cases never record private people or minors (working agreements); signatory details are encrypted and readable only by the lawyer and custodian roles.
- *Residual:* low to medium.
- *Enforcement:* Review (Patch 04 case review, Patch 08).

### Denial of service

**D1. Loss of the ledger, key store or KEK** (ransomware, deletion, disk failure, an unavailable custodian) · H · M
- *Mitigation:* a second party holds ledger copies; KEK escrowed with at least two custodians; restore drill; a written recovery procedure, because a corrupted last entry halts appends **by design** (fail closed). Losing the KEK makes every unshredded record unreadable.
- *Residual:* medium. More custodians also means more people who could be compelled (section 6).
- *Enforcement:* Review (the [restore drill](../operations/backups-and-restore.md#restore-drill) and [escrow check](../operations/key-management.md#the-escrow-copy), **not yet done by a host**); Policy only. Written since Patch 20: two-custodian escrow, rotation, recovery of a damaged ledger.

**D2. Flooding, and crafted or oversized input** (intake flooding; hostile attestations or orders fed to validators) · L to M · M
- *Mitigation:* intake rate-limiting belongs to the intake tool. In Nancy: memory-safe Rust, schema validation before any use, input size limits.
- *Residual:* low.
- *Enforcement:* Planned test (Patch 08: malformed and oversized inputs rejected; proposed).

### Elevation of privilege

**E1. Exporting more than intended** (a role used to pull records in bulk; the Patch 19 export) · H · L
- *Mitigation:* no automatic export; a named human approves each promoted record; exports read only the output of the suppression step.
- *Residual:* low.
- *Enforcement:* Active for the export (partial: since Patch 19 `nancy export` reads only `cases/public`, opens no store, and writes a record only with an `export_approved` ledger entry for that exact record; tests in `tests/export_cli.rs`. Free text in a sheet is not checked, and a role is a label). Planned test (Patches 13, 18); Review.

**E2. Overriding risk flags or the two-person rule** · H · M
- *Mitigation:* an override needs an enumerated reason code (no free text), a second approver, and a ledger event by role; overrides are reviewed at each release.
- *Residual:* medium.
- *Enforcement:* Planned test (Patch 13: a blocked record cannot be promoted without a logged override); Review.

## 5. Re-identification risk

Small datasets and rare cases make anonymisation weak, so Nancy treats every promoted record as possibly identifying and gates it twice: at promotion (Patch 13) and at publication (Patch 18). The concrete rules (small counts, a single named litigant, a small employer, small age groups, minors, unique timing, re-checking when public facts change) are in [`data-protection-design.md`](data-protection-design.md) section 4. The summary: a record that matches or extends something already public is **not promoted at all**; its facts come from the public record.

## 6. Legal compulsion

Nothing here is a legal conclusion. Technical facts are stated as facts; legal effects are marked as questions for Kamanau's lawyers (open questions 7, 9 and 17 to 19 in [`open-questions-for-kamanau.md`](../open-questions-for-kamanau.md)).

| What exists | Technical state | If ordered to produce it |
|---|---|---|
| Reporter identity, report content, evidence | **Not held by Nancy.** Held in the intake tool by whoever controls it | An order would reach the intake host or controller, not Nancy (who that is: open question 6) |
| Intake audit log | Not held by Nancy; records access and status events | Same |
| Ledger | Plaintext metadata and commitments; no content | Producible. It shows that cases exist, their events and times |
| Promoted records, orders, attestations | Ciphertext, readable only with key store **and** KEK | Producible in plaintext if custodians hold the KEK and are ordered to decrypt |
| Records already shredded | Key, salt and ciphertext destroyed | We cannot decrypt them. The ledger still shows that a record existed and was shredded |
| Backups and copies | Depends on retention and the restore rule (I6) | Anything still readable in a backup is producible |

**What we can truthfully say** if the red lines hold: Nancy holds no reporter identities and no plaintext reports; a shredded record's key and ciphertext were destroyed on this date; the ledger verifies up to its latest anchored head.

**What we cannot say:** that we cannot be compelled; that data is irreversibly gone; that shredding is legal deletion; that no copy exists anywhere.

**Open questions that change the design:**

- Does crypto-shredding count as deletion in Chilean law? (Q7)
- What does a court accept as evidence of deletion, and what does it make of an attestation? (Q9)
- **Legal hold.** Nancy exists to track other parties' deletion duties. If a case is, or may be, under a preservation duty, shredding its records could be treated as destroying evidence. Who can impose or lift a hold, and may Nancy shred meanwhile? Patch 06 has no hold event. (Q17)
- Are promoted records, commitments and ledger metadata personal data under the law in force today and from 15 October 2027? Who is controller and who is processor? (Q18; the dates are in the facts register as 🟡 until the Diario Oficial text is read)
- Where will the artefacts be hosted, and which authorities could reach the host or the custodians? Does professional secrecy cover case metadata when lawyers are the actors? (Q19)

## 7. Our own incident response

Everything in this section is a **proposal** to confirm with Kamanau and its lawyers. The legal duties that apply (who must be notified, by when) are open question 20.

| When | Action | Who |
|---|---|---|
| Suspicion | Stop writes, keep evidence, do not "clean up". Write what you saw with no personal data in the notes | Whoever noticed, then the maintainer |
| Within hours | Tell the Kamanau security contact and a lawyer. Decide whether to rotate the KEK or shred affected records, subject to any legal hold (Q17) | Maintainer, custodian, lawyer |
| Within a day | Establish scope: which stores, which time window, which records. Check ledger and anchors | Maintainer |
| Reporters | Nancy cannot contact reporters because it does not hold their identities. Any notice goes through the intake tool or Kamanau, who decide whether and how | Kamanau |
| Within about a week, when safe | Publish a plain advisory: what happened, what data classes were involved, what we changed. No personal detail, no speculation | Maintainer with Kamanau |
| Afterwards | Add the lesson to this model, and to `red-lines.md` if a new line was revealed | Maintainer |

Reports of vulnerabilities come in privately as set out in the disclosure policy, [`SECURITY.md`](../../SECURITY.md). The working procedure is [incident response](../operations/incident-response.md) (Patch 20).

## 8. Open risks, owners and decisions for other patches

Owners are roles. "Maintainer" is one person today.

**Decisions this model forces on later patches** (none of them is made here):

| # | Decision | Where | Why |
|---|---|---|---|
| P-1 | Timestamp granularity for `promoted`, whether `head` publishes `seq`, and whether to sign entries | ADR-0003, Patch 06 | I2, I3, R1 |
| P-2 | Patch 08 step 7 binds documents with a bare SHA-256, but Patch 06 requires **salted** commitments. An unsalted hash of a guessable or public document lets anyone confirm it belongs to a case, and shredding does not undo that. Use the salted scheme | Patch 08 | I2 |
| P-3 | Drift report without a case-to-report mapping | Patch 12 | I4 |
| P-4 | A reporter can ask for removal only if Nancy can find the record without identity. Proposal: a random withdrawal token handed to the reporter through the intake tool, with Nancy keeping only its salted hash. See [`data-protection-design.md`](data-protection-design.md) section 6 | Patch 13, Q21 | Data-subject rights |
| P-5 | If analysts load promoted records into Uwazi, those copies sit outside shredding | Open question 22 | I6 |
| P-6 | Key custody: at least two custodians reduces loss and coercion of one person, but widens who can be compelled. Patch 20 drafts two full copies with two custodians ([ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md)) | Q19, Q63 | D1, I7 |

**Recommended follow-ups to the repo's own checks:**

| # | Follow-up | Owner | Why |
|---|---|---|---|
| F-1 | Run `pre-commit` (including `detect-private-key`) in CI, not only on developer machines | Maintainer | I5 |
| F-2 | Add `cargo deny` or `cargo audit` to CI | Maintainer | T4 |
| F-3 | Require PR review and passing CI on `main`; add a red-lines box to the PR template | Maintainer | T3, E2 |
| F-4 | Confirm GitHub private vulnerability reporting is switched on for the repo | Maintainer | `SECURITY.md` points to it |
| F-5 | Extend `.gitignore` to the real file names Patches 06 and 07 choose for ledger, payload and key files | Maintainer | I5 |
| F-6 | Run a local GlobaLeaks instance and verify AS1 and AS2 | Maintainer | Section 3 |

**Residual risks accepted for now:** I3 (timing, high for a small organisation), I7 (one person holds every role), I8 (recipient workstation), T2 until the anchoring job runs in routine use (the code exists since Patch 14).

## 9. What we do not claim

- **No anonymity** beyond whatever the intake tool provides, and that is itself unverified (AS1, AS2).
- **No proof of deletion.** An attestation is a company's statement. A challenge test is one lawful check. Neither shows that data is absent from systems, backups, processors or trained models.
- **No legal deletion.** Crypto-shredding makes data unreadable to us. Whether that is deletion in law is open (Q7).
- **No immutability.** The ledger is tamper-evident. A truncated or rewritten ledger is detected only against an anchored head (Patch 14), and only while the anchors are checked against the authority's certificate or kept elsewhere.
- **No protection from the host.** Whoever controls the host and the KEK can read what has not been shredded.
- **No protection outside Nancy:** the recipient's workstation, the intake tool's own logs (GlobaLeaks keeps audit entries for five years unless the report still exists), exports, screenshots and copies.
- **No representativeness.** Records are self-reports in a small dataset.
- **No legal advice.** Nothing here is.
