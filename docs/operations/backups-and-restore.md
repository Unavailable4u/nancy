# Backups and restore

Part of the [operations manual](README.md). Why the rules differ per store: [data-protection design, section 3](../security/data-protection-design.md#3-stored-items) and [shredding limits](../security/shredding-limits.md#backups-can-bring-a-key-back).

## What to back up

| What | Backup set | Keep (proposal) | Who | Why this long |
|---|---|---|---|---|
| Ledger file | A: ledger | Life of the project; one copy with a second party | maintainer | It is the record, and the list of what must stay shredded |
| Anchors folder and the authority certificates | A: ledger, **and** a copy the host cannot reach | Indefinite | maintainer | They catch a cut or rewritten ledger |
| Key store | B: keys. Its own destination | **30 days at most**, then purged | custodian | An old copy can bring a shredded key back |
| Payload store | C: payloads | Life of the project | maintainer | Unreadable without keys |
| KEK | **Not a backup set.** The [escrow copy](key-management.md#the-escrow-copy) | Until rotated | custodian B | |
| Role register, operations log, contact sheet | D: paperwork | Life of the project | maintainer | No keys, no report content, no case ids |

**Never put the KEK in a set that holds anything it protects** (red line 15). Put B somewhere set A and C do not go. Encrypt every backup medium.

## Taking a backup
Take A, B and C when nothing is writing: a record added between two copies leaves one without the other. Set `LEDGER`, `KS`, `PL`, `BACKUP_A`, `BACKUP_B` and `BACKUP_C` to your paths first.

```bash
set -eu
umask 077
day=$(date -u +%F)
nancy ledger verify "$LEDGER"                 # never back up a failure over a good copy
install -d "$BACKUP_A/$day" "$BACKUP_B/$day" "$BACKUP_C/$day"
cp -a "$LEDGER" "$BACKUP_A/$day/"
if [ -d "$LEDGER.anchors" ]; then cp -a "$LEDGER.anchors" "$BACKUP_A/$day/"; fi
cp -a "$KS" "$BACKUP_B/$day/keystore"
cp -a "$PL" "$BACKUP_C/$day/payloads"
nancy ledger head "$LEDGER"                   # write seq and entry_hash in the operations log
```
Each day's folder is new; never copy over an older one.

## Purging key store backups
Folders are named by date, and the purge goes by the name, because a copy keeps the old file times.

```bash
cutoff=$(date -u -d '30 days ago' +%F)
for d in "$BACKUP_B"/20??-??-??; do
  [ -d "$d" ] || continue
  if [[ ${d##*/} < $cutoff ]]; then rm -rf -- "$d"; echo "purged ${d##*/}"; fi
done
```
Run it daily and **check that it ran**. Removing a file does not wipe it: where the medium keeps old blocks or versions (SSD, snapshots, object storage with versioning or retention locks), the purge is only as good as that layer. Use storage where you control expiry, and [rotate the KEK](key-management.md#rotating-the-kek) and destroy the old one to close what purging cannot.

## Restoring
Whoever restores can bring shredded records back to life. Follow the order.

1. **Stop** the jobs and any user. Write down why you are restoring. If it may be an [incident](incident-response.md), keep the broken state: copy it aside, do not clean it.
2. **Take the newest ledger copy that exists**, which is often *not* the one from the same day as the key store backup. A replay only re-destroys what the ledger you give it knows was shredded. An older ledger lets later shreds come back.
3. **Check that ledger** against evidence from outside the host:
   ```bash
   nancy ledger verify "$LEDGER" --anchors /off-site/copy --ca-file /srv/nancy/authority-ca.pem
   ```
   Compare `nancy ledger head` with the last line in the operations log and with the second party's copy. A ledger that ends **before** a head you recorded or anchored is not the newest: find it.
4. **Restore the key store and payload store** into new, empty directories. A key store backup from before a rotation opens only with the old KEK; if that was destroyed, as it should be, use a backup taken after the rotation.
5. **Replay the shreds, before anything else touches the stores:**
   ```bash
   nancy shred replay "$LEDGER" --keystore "$KS" --payloads "$PL" --kek "$KEK"
   ```
6. **Check.**
   ```bash
   nancy promote audit "$LEDGER" --keystore "$KS" --payloads "$PL" --kek "$KEK" \
     --taxonomy /opt/nancy/taxonomy/v0
   nancy lifecycle status "$LEDGER"
   ```
   and `nancy shred check` on some records, among them one added shortly before the backup. A record added **after** the backup is in the ledger and in no store: it is lost, and says so when checked. Do not re-add it under the old entry; there is no way to, by design.
7. **Log** date, role, which backups, the head before and after, what replay destroyed again, and what was lost. Tell the lawyer if a shredded record had come back.

## A damaged ledger
If `nancy ledger verify` fails, every append stops. That is intended. **Never edit the file in place.**

1. Copy the damaged ledger and its anchors aside, read-only. Open an [incident](incident-response.md).
2. **If only the last line is incomplete** (a crash or full disk: the file does not end with a newline), build a candidate from the complete lines, in a new file:
   ```bash
   sed '$d' damaged.ledger.jsonl > candidate.ledger.jsonl
   nancy ledger verify candidate.ledger.jsonl --anchors /off-site/copy
   ```
   Use this only when the file really lacks its final newline (`tail -c1 damaged.ledger.jsonl | wc -l` prints `0`).
3. **For any other damage** (a failure in a complete line), treat it as tampering until shown otherwise. Use the newest copy that verifies against the off-site anchors.
4. Compare the candidate's head with the operations log and the second party's copy. Entries after the candidate's head are gone; list what you know about them.
5. Both custodians agree; put the candidate in place; run [Restoring](#restoring) from step 5; anchor the new head; log it.

## Restore drill
Quarterly (proposal), on a **separate** machine or account, by someone who did not write these pages if possible.

### With synthetic data
Run this in an empty directory. It needs only `nancy`. It adds two records, backs up, shreds one, restores the old backup, and shows the shredded key coming back and being destroyed again.

```bash
# restore-drill
set -eu
umask 077
mkdir -p live/keys backup kekdir
L=live/ledger.jsonl; KS=live/keys/keystore; PL=live/payloads; KEK=kekdir/drill.kek
S=(--keystore "$KS" --payloads "$PL" --kek "$KEK")
nancy ledger init "$L"
nancy shred init "${S[@]}"
add() {
  echo "{\"synthetic\": $1}" | nancy shred add "$L" "${S[@]}" --case-id "$(nancy ledger new-case-id)" \
    --event reported --role custodian --payload-file - | sed -n 's/^record id: //p'
}
first=$(add 1); second=$(add 2)
cp -a "$KS" backup/keystore; cp -a "$PL" backup/payloads
nancy shred record "$L" "${S[@]}" --record-id "$first"
rm -rf "$KS" "$PL"; cp -a backup/keystore "$KS"; cp -a backup/payloads "$PL"   # the restore
nancy shred replay "$L" "${S[@]}" | tee replay.txt
grep -q "1 keys and 1 ciphertexts that had come back" replay.txt
if nancy shred check "$L" "${S[@]}" --record-id "$first"; then echo "DRILL FAILED"; exit 1; fi
nancy shred check "$L" "${S[@]}" --record-id "$second"
nancy ledger verify "$L"
echo "DRILL PASSED"
```
The refusal it prints for the first record is the expected result. Delete the directory afterwards.

### With the real backups
Same steps as [Restoring](#restoring), into a scratch location on a machine under the same rules as the host, with custodian B's escrow copy. Destroy the scratch copies afterwards: they are a new copy of every key.

### Drill record (keep outside git)

| Date | Who (roles) | Synthetic or real backups | Time taken | Passed | What was unclear in these pages |
|---|---|---|---|---|---|
| | | | | | |
