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
| That entries were not **cut off the end** | Removing the last entries leaves a shorter ledger that is still a valid chain. The check passes. This is expected and is pinned by a test. | Anchor the head (`nancy ledger anchor`, Patch 14: an outside time-stamp on the head). `nancy ledger verify` then fails if the ledger is cut back past the latest anchor. Entries after it are not covered until the next anchor. See [the anchoring guide](../guides/ledger-anchoring.md) and the caveat below. |
| That the **whole file was not rewritten** | A chain shows consistency, not authorship. Someone with write access can change an entry and recompute every later hash. The result verifies. | An anchor made before the change: the anchored entry is no longer in the file, and `nancy ledger verify` says so. **But the anchors folder sits next to the ledger**, so someone who can rewrite the ledger can replace or delete it too. Check tokens against the authority's certificate (`--ca-file`) and keep a copy of the folder where the ledger's host cannot reach it (`--anchors`). A second party holding a copy of the ledger does the same job. |
| That an event **happened** | The ledger records what was written by whoever could write. A false entry chains as well as a true one. | Evidence outside the ledger (the commitment, below, and the documents it commits to). |
| **When** an event happened | `ts` is the clock of the machine that wrote it. The check only requires that it does not go backwards. | Anchoring: a time-stamp proof shows a head existed by a given time (Patch 14). That bounds the time of the entries up to it, to the accuracy of the authority or of Bitcoin; it does not make `ts` itself true. |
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
Compare the printed pair with one you recorded earlier or that a second party holds. A ledger that now ends at a lower `seq`, or at a different hash for the same `seq`, has been cut or rewritten.

Since Patch 14 Nancy can do the comparison against a time-stamped head:
```bash
nancy ledger anchor FILE --method tsa            # step 1: what to get stamped; Nancy sends nothing
nancy ledger anchor FILE --method tsa --proof answer.tsr   # step 2: store the authority's answer
nancy ledger verify FILE --ca-file authority-ca.pem        # chain, anchors, token signatures
nancy ledger verify FILE --anchors /copy/kept/elsewhere    # against a copy the host cannot touch
```
`nancy ledger verify` exits 1 if the ledger ends before an anchored entry or holds a different entry at its position. With no anchors, a bare verify passes and prints a reminder that cuts cannot be seen; with `--anchors` or `--ca-file`, having nothing to check is exit 1, and `--ca-file` also needs at least one time-stamp signature to verify (Patch 20). Read [the anchoring guide](../guides/ledger-anchoring.md) for what an anchor does not cover: entries after the latest one, and an anchors folder that was itself replaced.

## Wording
Say "tamper-evident". Do not say a ledger cannot be changed: a file can be changed, and the claim is only that a change shows. Say "committed", not "stored", for payloads: the ledger never holds them.
