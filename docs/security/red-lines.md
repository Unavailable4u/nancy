# Red lines

- **Status:** final for Patch 02 (v1), 2026-11-30; line 5 rewritten by Patch 18 ([ADR-0014](../decisions/ADR-0014-aggregates.md)); enforcement notes of lines 15 and 16 updated by Patch 20 ([ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md)). Lines 1 to 8 are the original list, unchanged in wording and number. Lines 9 to 17 were revealed by writing the [threat model](threat-model.md).
- Each line has an enforcement note. Add a line whenever a patch reveals one, and give it an enforcement note too. Per `docs/03-working-agreements.md`, a change to this list gets an ADR.

**Enforcement words:** **Active** = a check exists in the repo today. **Planned test** = a named patch should add an automated test; it does not exist yet. **Review** = a named human checkpoint. **Policy only** = nothing checks it.

As of this patch the repo holds only a CLI scaffold, so most lines depend on **Planned test**, **Review** or **Policy only**. That is the honest state, not a gap to hide.

Nancy must never:

## 1. Store reporter identity in the Nancy layer

- **Why:** the intake tool owns identity separation. Asset A1; threats I3, I4.
- **Enforcement:** Planned test (Patch 05: the generated schema has no field that can hold a name or contact, and rejects unknown fields; Patch 13 tests). Review (Patch 13 acceptance).

## 2. Store raw neural or biometric data, or any evidence file

- **Why:** Nancy stores commitments and metadata only. Assets A2, A3; threat I9.
- **Enforcement:** Active for the ledger (Patch 06: an entry has exactly nine fixed fields, and the verifier and the tests in `tests/ledger_verify.rs` reject any extra or missing field, so no content or free-text field fits). Active for receipts (Patch 14: `nancy receipt hash` streams a file, prints only its SHA-256, and writes nothing; `tests/receipt_cli.rs` lists the directory before and after and compares it; a receipt file holds a hash and a time, never a name or content). Review.

## 3. Put a GlobaLeaks receipt, token or credential into the ledger or any log

- **Why:** a receipt gives access to a report. Threats I4, I5.
- **Enforcement:** Active for the ledger (Patch 06: `case_id` is a UUID version 4, `actor_role` and `event_type` come from fixed lists, and a forged entry with a receipt-like `case_id` or a name as role fails verification; the ledger has no free-text field at all). Review (every patch touching logging). Policy only for free-form operator notes elsewhere.

## 4. Export anything from the intake tool without a named human approving that record

- **Why:** no automatic export, no scheduled job, no API pull. Threat E1.
- **Interpretation:** a specific accountable person decides. The ledger records that person by **role**, not name; the role-to-person list is kept by Kamanau, outside Nancy.
- **Enforcement:** Active (partial: since Patch 13, `nancy lifecycle transition` refuses `promoted`, and `Gate::promote` is the one code path that writes a promotion with a record. It refuses `system`, and needs a form whose decision names a second approver or the recorded exception; tests in `tests/promotion.rs` and `tests/promotion_cli.rs`. `nancy ledger append` and `nancy shred add` can still write a `promoted` event, as they can write any event; `nancy promote audit` finds such an entry because no valid record of the gate is behind it. Roles are labels, so none of this shows that a named person decided). Review. Patch 01 found no scripted access for recipients, so the design has no automated path to protect.

## 5. Publish aggregates below the suppression threshold

- **Why:** small counts identify people. Threat I1.
- **Until *k* is set by Kamanau, publish no reporter-derived counts at all.** Patch 18 built the suppression, but *k* is still a placeholder (open questions 35 and 53), so every release is a draft.
- **Enforcement:** Active (partial: since Patch 18 `nancy aggregate build` hides every count below *k* and the cells that would let a reader work them out, `check` refuses a pair of releases that would reveal a hidden cell, and `report` refuses a release that shows a cell below its own *k*; `tests/aggregate.rs` searches every small table and pair of releases, and property tests cover random counts. A release is `publishable: false` and nothing sets it, so every report carries a draft banner. The tests cover small tables, not large ones; the check compares only the releases it is given; nothing stops someone from copying counts out of the ledger by another route). Review (external re-identification attempt, Patch 18 step 5: **not done**).

## 6. Include real personal data in the repo, CI, demos, screenshots or issue reports

- **Why:** the repo is public and permanent in history. Threat I9.
- **Enforcement:** Active (partial: `.gitignore` blocks `data/private/` and common key and database files, and the `guard` CI job fails if git tracks a file with one of those names, even after `git add -f`; it cannot tell whether a file with an ordinary name holds personal data). Review (PR template data-safety boxes). Policy only for screenshots and issues.

## 7. Claim that deletion is proven when only an attestation was received

- **Why:** an attestation is a company's statement. Threat S1, and Patch 08's "does not prove" rule.
- **Enforcement:** Planned test (Patch 08: outcome states are an enum, with no "verified" value). Review (every document that describes deletion).

## 8. Ship a feature that needs legal content before Kamanau's lawyers have reviewed it

- **Why:** request templates and pathway advice are legal content. Working agreements.
- **Enforcement:** Review (Kamanau sign-off recorded in the ADR or patch PR). Policy only otherwise.

## 9. Store or log an identifier that links a Nancy record to an intake record, or derive `case_id` from one

- **What counts:** report id, receipt, tip id, user id, or a hash of any of them, and any table mapping between the two systems.
- **Why:** it voids the intake tool's identity separation. Threats I3, I4. Patch 12's drift report must be designed without such a mapping.
- **Enforcement:** Active (partial: since Patch 06 the only way to create a `CaseId` is `CaseId::random()`, which uses operating-system randomness, and reading an existing id checks that it is a UUID version 4; a shape check cannot show that an id was not derived from a receipt, so that part is Review). Review (Patch 12 design; any code that parses a `case_id` from outside).

## 10. Accept free text from reporters into any Nancy record

- **Why:** free text is the easiest route to re-identification. Threat I1; Patch 05 leaves it out of the schema on purpose.
- **Enforcement:** Active for the promotion form (Patch 13: the form has no field that takes text, every value must be an active taxonomy term, the finished record is validated against the incident schema before it is sealed, and no error message quotes what was typed; tests in `tests/promotion.rs`). Planned test (Patch 05: no free-text property in the generated schema). Policy only for staff-written notes in challenge records, which must stay free of reporter detail.

## 11. Write key material, salts, plaintext payloads or tokens to logs, error messages, panic output, test output or crash reports

- **Why:** this is how keys leak in practice. Threat I5.
- **Enforcement:** Active (partial: since Patch 07, `DataKey`, `Salt` and `Kek` have no `Debug` or `Display`, so printing one does not compile, and tests in `tests/shred_lifecycle.rs` and `tests/shred_cli.rs` plant marker strings and check that errors and CLI output never contain a key, salt, nonce, plaintext or ciphertext marker; it does not cover a new type someone adds without those derives left off, or output written by code outside the tests). Active (partial: `.gitignore` key patterns; since Patch 06, canonicalisation errors name the rule and never a key or value, tested in `src/ledger/canonical.rs`). Review.

## 12. Send reporter-derived data or case metadata to a third-party service

- **What counts:** hosted AI models, analytics, error reporting, cloud documents, chat tools, an AI assistant session.
- **Exception:** public company terms may be sent to a model for tagging only as Patch 15 allows, with model and prompt versions recorded.
- **Why:** it puts data outside every control in this model. Threat I9.
- **Enforcement:** Active (partial: `cargo deny check` in the `guard` CI job fails if a known HTTP client or telemetry crate enters the dependency tree; it cannot see a network call made with `std::net` or a crate not on the list). Review (PR template; Patch 15). Policy only otherwise. Today the CLI has no network code.

## 13. Access a company's or third party's systems without permission, or take any automatic action that contacts them

- **Allowed:** fetching public pages that anyone can fetch (the terms collection); lawful requests sent by a human.
- **Not allowed:** probing, credentialed access, scraping behind a login, automatic sending of requests, orders or messages.
- **Why:** challenge tests must stay lawful and falsifiable. Patch 08, boundary TB5a.
- **Enforcement:** Active (partial: the same `cargo deny check` bans HTTP client crates, so Nancy's own code cannot start contacting a company's systems through a listed crate; it does not cover how people use Open Terms Archive or other tools around Nancy). Review (Patches 08, 09). Policy only otherwise.

## 14. Describe Nancy's guarantees in stronger words than the design supports

- **Not "immutable"** (say tamper-evident). **Not "verified deletion"** (say attested and challenged). **Not "anonymous"** beyond the intake tool's own claim. **Not "legally deleted"** for shredding, until Kamanau's lawyers answer open question 7.
- **Why:** over-claiming is what a company's lawyer attacks first. Section 9 of the threat model.
- **Enforcement:** Active (partial: `scripts/claims-lint.sh` in the `guard` CI job fails on a fixed list of over-strong words in the README, `docs/` and `taxonomy/`, with `docs/research/`, `docs/patches/` and this file skipped; it catches only the words on its list, not a strong claim in other words). Review (docs and PR text).

## 15. Keep the KEK in the same place, or the same backup set, as the data it protects

- **Why:** otherwise one theft or one restore undoes the encryption. Threats I5, I6.
- **Enforcement:** Active (partial: `Kek::load` refuses a KEK file that group or others can access, and the demo and CLI help keep the KEK in its own directory; since Patch 20 every command that opens a key store, and `rotate-kek` for the new KEK, refuse a KEK file inside the key store or payload store, tested in `tests/shred_cli.rs` and `tests/kek_rotation.rs`; nothing stops someone placing the KEK in a backup set). Review ([operations manual](../operations/key-management.md) and [restore drill](../operations/backups-and-restore.md#restore-drill)). Policy only otherwise.

## 16. Commit key material, key stores, ledgers or payload stores to git

- **Why:** git history is permanent. Threat I5.
- **Enforcement:** Active (partial: `.gitignore` covers `*.key`, `*.pem`, `keystore/`, `ledger.jsonl`, `*.sqlite`, `*.db`; the `detect-private-key` hook now also runs in the `guard` CI job, and `scripts/check-no-forbidden-files.sh` checks the tracked file names; neither can see key material saved under an ordinary name or in a format the hook does not recognise). Review (PR template). Patch 06 added `*.ledger.jsonl` to `.gitignore` and to the tracked-file check; Patch 07 did the same for the file names it chooses (`*.kek`, `*.enc`, `*.shredded`, `keystore.meta`, `payloads.meta`, `payloads/`), and Patch 20 for `keystore.retired`.

## 17. Let a record the risk checklist flagged pass without a logged override

- **Why:** an unlogged exception is how a rare case gets published. Threats I1, E2.
- **Enforcement:** Active (partial: since Patch 13 a blocked record cannot be promoted without an override and a second approver in a human role other than the proposer's, and a flagged one needs a recorded confirmation per item; a refusal writes nothing; tests in `tests/promotion.rs`. The override and the roles are recorded in the sealed record that the `promoted` entry commits to, **not as a separate ledger event**, because a new event type changes the ledger format (ADR-0009, open question 37); they are lost if the record is shredded. The recipient's answers to the three checklist questions are taken as given). Review (overrides read at each release with `nancy promote audit`).
