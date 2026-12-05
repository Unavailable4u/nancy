# Key management

Part of the [operations manual](README.md). Design: [ADR-0004](../decisions/ADR-0004-crypto-shredding.md); rotation: [ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md).

## The keys

| Key | What it protects | Where | If lost | If copied by someone else |
|---|---|---|---|---|
| KEK (32 random bytes) | Wraps every record's keys | Working copy with custodian A; escrow copy with custodian B | Every record that is not shredded is unreadable, for good | With a copy of the key store and the payload store, every record in them can be read |
| Per-record key and salt | One record | Key store, wrapped by the KEK | That record is unreadable | Only useful once unwrapped |

Nancy has no signing keys of its own today. The certificate of the time-stamp authority is public; keep every version you ever used beside the tokens it checks.

## Rules
1. **Two custodians, two copies, two places.** Neither copy is stored with the key store, the payload store or any backup of them (red line 15).
2. Mode 0600. Never in git, a message, a ticket, a cloud drive, a photograph or a printout.
3. The working copy is mounted only while someone works.
4. Do not split the KEK with a home-made method (threat model AS4). If the host wants a threshold scheme, that is a new decision record and a reviewed tool.
5. Never print the KEK, or a hash of it, into a log.

## The escrow copy
Made by both custodians, together, right after `nancy shred init` and after every rotation.

```bash
# Both media mounted. KEK_A is the working copy, KEK_B the new escrow medium.
install -m 600 "$KEK_A" "$KEK_B"
cmp -s "$KEK_A" "$KEK_B" && echo "copies are identical"
```
Prove that it works, using **only** the escrow copy:
```bash
nancy shred check "$LEDGER" --keystore "$KS" --payloads "$PL" --kek "$KEK_B" --record-id <a record id>
```
It prints that the record decrypts and matches the ledger, and never the content. On a store with no record yet, `nancy shred replay` with the same flags opens the store and so proves the KEK fits it.

Custodian B takes the medium away: sealed, in a place custodian A cannot open alone. Write in the operations log the date and where **kind** of place, not the exact one.

**Quarterly escrow check:** custodian B brings the medium, runs the `shred check` above, and takes it back. A copy that was never tried is not a copy.

## Rotating the KEK

### When
- Yearly (proposal).
- A custodian leaves or changes.
- A KEK copy is lost, or may have been seen.
- After shredding records whose keys sit in key store backups, on the schedule the lawyer and custodians agree. This is what makes forgotten backup copies of those keys useless, **once step 6 is done**.

### What rotation does not do
It re-wraps keys. It does **not** change any record's own key and does not re-encrypt anything. Someone who already copied an old KEK **and** an old key store holds the record keys themselves; rotating afterwards takes nothing back from them. Treat that as exposure ([incident response](incident-response.md#a-kek-may-have-been-seen)).

### Steps
Both custodians. Nothing else may be running; Nancy locks the ledger and the old store while it works.

```bash
LEDGER=/srv/nancy/ledger/case.ledger.jsonl
KS=/srv/nancy/keys/keystore            ; NEW_KS=/srv/nancy/keys/keystore-2027
PL=/srv/nancy/data/payloads
KEK=/media/nancy-kek/nancy.kek         ; NEW_KEK=/media/nancy-kek-new/nancy.kek
```
1. **Check.** No incident is open that says to keep the old material as evidence, and no legal hold forbids destroying it. `nancy ledger verify "$LEDGER" --anchors /off-site/copy` passes.
2. **Rotate.**
   ```bash
   nancy shred rotate-kek "$LEDGER" --keystore "$KS" --payloads "$PL" --kek "$KEK" \
     --new-keystore "$NEW_KS" --new-kek "$NEW_KEK"
   ```
   If it fails, nothing changed: read the message, fix the cause, run it again. If the process was killed half way, remove `$NEW_KS` and `$NEW_KEK` (the old store is only retired at the very end) and run it again.
3. **Read the counts.** "Carried" plus "shredded" is the number of records the old store knew. Investigate any warning before going on:
   - *keys of shredded records left behind*: a backup was restored without a replay, or a shred was interrupted;
   - *keys with no ledger entry*: an interrupted add, or an older ledger than the store;
   - *other files*: something in the directory that Nancy did not put there.
4. **Check every record with the new material.**
   ```bash
   for f in "$NEW_KS"/*.key; do
     [ -e "$f" ] || continue
     b=$(basename "$f" .key)
     nancy shred check "$LEDGER" --keystore "$NEW_KS" --payloads "$PL" --kek "$NEW_KEK" \
       --record-id "${b%.*}:${b##*.}" || echo "FAILED: see above"
   done
   nancy promote audit "$LEDGER" --keystore "$NEW_KS" --payloads "$PL" --kek "$NEW_KEK" \
     --taxonomy /opt/nancy/taxonomy/v0
   ```
   Records listed as "no ledger entry" in step 3 fail this check; that is expected and is the thing to investigate.
5. **Switch over.** Point scripts and notes at `$NEW_KS` and `$NEW_KEK`. Make and test the new [escrow copy](#the-escrow-copy). Take a fresh backup of the new key store.
6. **Destroy the old material.** Until this is done, rotation has closed nothing.
   - the old working KEK and the old escrow copy;
   - the old key store (`$KS`, now marked `keystore.retired`);
   - **every backup of the old key store.**

   Destroy media in the way that fits it (destroying the volume or the medium is better than deleting a file). Write in the operations log what was destroyed, by which role, on which date.

### Undoing a rotation
Only if step 4 fails **and nothing has been added to or shredded in the new store**: remove `$NEW_KS` and `$NEW_KEK`, then delete the file `keystore.retired` in the old store. Never do this after the new store was used: a shred done there would be undone.

## Losing a copy

| Lost | What to do |
|---|---|
| The working copy, escrow intact | Make a new working copy from escrow. Then rotate, because a lost medium may be a found medium |
| The escrow copy, working copy intact | Make a new escrow copy the same day. Then rotate |
| A custodian, with their medium recoverable | Appoint a replacement, rotate |
| Both copies | Records that are not shredded cannot be read. There is no recovery and no back door. Record it as an incident; tell the lawyer; the ledger and its anchors remain valid |

## Rotation log (keep outside git)

| Date | Reason | Carried | Shredded | Warnings and what they were | Escrow tested | Old KEK destroyed | Old store and backups destroyed |
|---|---|---|---|---|---|---|---|
| | | | | | | | |
