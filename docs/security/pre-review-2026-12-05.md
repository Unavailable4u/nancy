# Pre-review findings, 5 December 2026

> **This is not the independent review that Patch 20 asks for.** It was done by an AI assistant that also wrote the fixes, and that had a hand in building this project's code. It is a clean-up before handing the code to a reviewer. Do not cite it as a security review, an audit or an assurance of any kind. The independent review has [its own brief](independent-review.md) and **has not happened**.

## What was looked at, and how
- Reading the code for the ledger, shredding, anchoring and receipts, the promotion gate, the export, the claims feed's git call and site output, the guard scripts, the example jobs and the CI workflow.
- Reproducing each suspected fault with a test or a command on synthetic data before fixing it.
- **Not done:** fuzzing; a source audit of dependencies; formal analysis; running GlobaLeaks (threat model AS1, AS2); anything about the deletion-evidence protocol, **which is not built** (Patch 08); side channels; any test on a real deployment.

Severity is the author's judgement, for a deployment with real data (there is none).

## Findings fixed in this patch

| ID | Severity | Finding | Fix | Test |
|---|---|---|---|---|
| R-01 | High | `nancy ledger verify --ca-file` exited 0 on a ledger whose anchors folder held only a made-up OpenTimestamps proof. Such a proof is read for shape, never checked, so a rewritten ledger with a replaced folder passed the very check the threat model (T2) said would stop it. An unchecked anchor could also move forward the line "any cut behind seq N is detected" | With `--ca-file`, at least one time-stamp token must have its signature checked, and the line names the latest checked one | `tests/ledger_anchor.rs` |
| R-02 | Medium | `--ca-file` with no anchors, and `--anchors` naming an empty folder, passed with a note. A job pointed at a wrong or emptied off-site copy would stay green | Asking for a check and having nothing to check is now exit 1. The example job asks only when there is something to check | `tests/ledger_anchor.rs`, `tests/anchor_job.rs` |
| R-03 | Medium | `nancy promote audit` counted an entry as shredded because a `record_shredded` event existed. That event can be written with `nancy ledger append`, destroying nothing, and the audit then stopped looking at the record | The audit reports a problem if the key of a "shredded" record is still in the key store | `tests/promotion.rs` |
| R-04 | Medium | A KEK file inside the key store or payload store was accepted, so every backup of the store carried the key that opens it (red line 15) | Commands that open the stores refuse it | `tests/shred_cli.rs` |
| R-05 | Low | The CI workflow did not limit the permissions of its token | `permissions: contents: read` | None; read `.github/workflows/ci.yml` |

## Gap closed while writing the operations manual
KEK rotation was described in ADR-0004 as a documented procedure, but no safe procedure existed. `nancy shred rotate-kek` and [key management](../operations/key-management.md) add one ([ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md)). **This is new code that handles key material and needs the reviewer's attention first.**

## Open, not fixed

| ID | Severity | Observation | Current handling |
|---|---|---|---|
| O-01 | High, by design | The KEK is a plain file. Whoever has the host and the KEK reads everything not shredded; two-custodian escrow is procedure only | [Key management](../operations/key-management.md); a hardware key or KMS is a later upgrade |
| O-02 | High, by design | Roles are labels; a second approver is recorded, not authenticated. Anyone with write access can append any event | Threat model R1; open questions 34 and 37 |
| O-03 | Medium | `nancy shred replay` knows only what the ledger it is given knows. Replaying with an older ledger lets later shreds come back | [Restore order](../operations/backups-and-restore.md#restoring): newest ledger, checked against off-site anchors |
| O-04 | Medium | Deleting or replacing the anchors folder defeats a bare `ledger verify` (a note only) | Documented limit; use `--ca-file` and an off-site copy |
| O-05 | Low | Two shreds of one record running at once can append two `record_shredded` entries | Harmless to destruction and to verification; untidy |
| O-06 | Low | Promotion overrides live in the sealed record and are lost when it is shredded | Open question 37 |
| O-07 | Low | CI actions are pinned by tag, not by commit hash | Pin before the first release if the reviewer agrees |
| O-08 | Not assessed | The deletion-evidence protocol does not exist | It needs its own review when built |

## Looked at and nothing found
This means only that this pass found nothing: the arguments passed to `openssl` and to `git` (no shell), the CSV formula guard, escaping in the claims site's HTML and XML, and file names taken from anchor records.
