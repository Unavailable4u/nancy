# ADR-0016: KEK rotation, and the hardening that came out of the Patch 20 pre-review

- **Status:** proposed (accepted on merge of Patch 20). **No independent reviewer has seen it.**
- **Date:** 2026-12-05
- **Decided by:** maintainer, on review of the Patch 20 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 20 guide](../patches/PATCH-20-handover.md) asks for an operations manual that covers key rotation, and names its pitfall: leaving key custody to one person. [ADR-0004](ADR-0004-crypto-shredding.md) said KEK rotation was documented and not automated. In fact no safe manual procedure existed: each record's keys are wrapped under a key derived from the KEK, so "rotate the KEK" means re-wrapping every key file, and nothing could do that without handling key bytes by hand.

While preparing the handover, an AI-assisted pre-review ([findings](../security/pre-review-2026-12-05.md)) also found places where a check passed when it had checked nothing, or where a rule the documents state was not applied. Changing what a command accepts, and changing a red line's enforcement, need a decision record ([working agreements](../03-working-agreements.md)).

## Options considered

**Rotation**
- *A written procedure using shell tools.* It would unwrap keys outside Nancy, which means key bytes in files and shell history. Refused (red line 11).
- *Re-encrypt every record under new data keys.* Changes the payload store, and the commitment would need the same salt anyway. It would help against someone who already holds an old KEK **and** an old key store only if every older copy of the ciphertext were also destroyed. Not built; recorded as a limit.
- *Rewrite the key store in place.* A crash half way leaves a store that neither KEK fully opens. Refused.
- *Write a new key store and a new KEK beside the old ones, check them, then retire the old store; a person destroys the old material.* Chosen.

**Escrow of the KEK**
- *Split the KEK into shares in Nancy.* That is home-made cryptography (threat model AS4). Refused. A reviewed threshold tool could be proposed in a later ADR.
- *Two full copies, on separate media, held by two named custodians in separate places.* Chosen as the procedure. Nancy cannot enforce it.

## Decision

### `nancy shred rotate-kek`
```
nancy shred rotate-kek LEDGER --keystore OLD --payloads PL --kek OLD_KEK --new-keystore NEW --new-kek NEW_KEK
```
- Only the wrapping changes. `K_r`, `S_r`, the payload store and the ledger stay as they are.
- The ledger is held with a shared lock and the old store with an exclusive one, so nothing is added or destroyed while it runs.
- The ledger is believed over the old store: a key the ledger says was shredded is not carried over. Its marker is.
- Every carried key is read back from the new store and compared before the old store is retired.
- If any step fails, the new store and the new KEK are removed and the old ones are unchanged.
- A store that holds keys, none of which the ledger knows, is refused (the wrong ledger).
- A retired store (`keystore.retired`) is refused by every command, so nobody keeps working in it by mistake.
- **Nothing old is destroyed.** The gap that rotation closes stays open until a person destroys the old KEK and every copy of the old key store ([key management](../operations/key-management.md)).

### Checks that now fail where they passed
- `nancy ledger verify --anchors DIR`: if there is no anchor in `DIR`, the command exits 1. (A bare `nancy ledger verify`, which looks in the default folder, still passes with a note.)
- `nancy ledger verify --ca-file CA`: exits 1 unless at least one time-stamp token had its signature checked. OpenTimestamps proofs do not count: Nancy does not check them against Bitcoin. The line "any cut behind seq N is detected" then names the latest anchor **whose signature was checked**.
- Every command that opens a key store refuses a KEK file that sits inside the key store or the payload store (red line 15).
- `nancy promote audit` reports a problem for an entry the ledger calls shredded while its key is still in the key store.

`examples/anchor_job.sh` asks for these checks only once there is something to check, so a first run, or a run after the authority did not answer, still works.

## Consequences
- **Behaviour change.** A script that ran `nancy ledger verify --ca-file …` on a ledger with no token, or `--anchors` on an empty folder, and treated exit 0 as fine, now gets exit 1. That exit 0 was the fault.
- Red line 15 gains a partial check. It still cannot see a KEK placed in a backup set.
- Rotation does not help against someone who copied an old KEK **and** the old key store: they hold the record keys themselves. It only makes sure that copies destroyed later, or never leaked, cannot be opened with the current KEK, and that destroying the old KEK makes forgotten old key store copies unreadable.
- Escrow is procedure, not code. Nancy cannot tell how many copies of a KEK exist or who holds them.
- A new KEK means the second custodian's copy must be replaced at the same time.
- The ledger gets no event for a rotation: a new event type would change the ledger format (ADR-0003). The rotation log in the operations manual is the record.
