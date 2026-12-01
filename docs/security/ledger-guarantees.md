# What the ledger does and does not prove

The Nancy case ledger (Patch 06, [ADR-0003](../decisions/ADR-0003-ledger-format.md)) is **tamper-evident**: if someone changes it, a check can show that. It is not a way to stop anyone changing it, and it is not proof that the events in it happened. Use these words, and no stronger ones (red line 14).

## What a verified ledger shows
Given a ledger file that passes `nancy ledger verify` (or `python3 scripts/verify_ledger.py FILE`):

- **Entries have not been changed since they were chained.** Changing any single byte of any entry is detected, and the check names the entry.
- **No entry has been removed from the middle, inserted, duplicated or reordered.** Each of these is detected.
- **Time never goes backwards** between entries. (That is all it says about time; see below.)
- **Entries hold only fixed fields**: a random case id, an event type from a list, a role from a list, and hashes. There is no field that can carry a name, a contact, a receipt or free text, so none can ride along.

## What it does not show

| It does not show | Why | What helps |
|---|---|---|
| That entries were not **cut off the end** | Removing the last entries leaves a shorter ledger that is still a valid chain. The check passes. This is expected and is pinned by a test. | Publish or anchor the head (`nancy ledger head`) somewhere the ledger's keeper cannot edit, and compare. Patch 14 adds anchoring (timestamp proofs). |
| That the **whole file was not rewritten** | A chain shows consistency, not authorship. Someone with write access can change an entry and recompute every later hash. The result verifies. | A head published or anchored before the change. If it no longer matches, the rewrite is exposed. A second party holding a copy does the same job. |
| That an event **happened** | The ledger records what was written by whoever could write. A false entry chains as well as a true one. | Evidence outside the ledger (the commitment, below, and the documents it commits to). |
| **When** an event happened | `ts` is the clock of the machine that wrote it. The check only requires that it does not go backwards. | Anchoring: a timestamp proof shows a head existed by a given time. |
| **Who** acted | `actor_role` is a label. v1 has no signatures. | Signatures are a possible later addition; they are not part of v1. |
| What a payload **says** | The ledger stores `SHA-256(domain, salt, canonical(payload))`. Only someone holding the payload and its salt can show the commitment matches. Once the salt is destroyed (shredding, Patch 07) nobody can. That is the design. | Keep payloads and salts in the payload store, not here. |
| That a case **is hidden** | Anyone who gets the file sees that cases exist, which event types occurred and when. Entry content stays out; the pattern does not. | Treat the file as confidential (it is created readable by its owner only) and keep copies with parties you trust. |
| That the file **survives** | Deleting the file deletes the ledger. | A second copy with a second party (data-protection design, backups). |

## Checking a ledger without trusting Nancy's code
```bash
python3 scripts/verify_ledger.py FILE
```
The script uses only the Python standard library and was written from ADR-0003, not from the Rust code. `scripts/differential_check.py` runs both verifiers over about 14,000 damaged copies of a ledger and fails if they ever disagree.

## Checking for truncation
```bash
nancy ledger head FILE        # prints seq and entry_hash
```
Compare the printed pair with one you recorded earlier or that a second party holds. A ledger that now ends at a lower `seq`, or at a different hash for the same `seq`, has been cut or rewritten. `nancy ledger verify` prints a reminder of this every time it succeeds.

## Wording
Say "tamper-evident". Do not say a ledger cannot be changed: a file can be changed, and the claim is only that a change shows. Say "committed", not "stored", for payloads: the ledger never holds them.
