# Project end, and the data destruction schedule

Part of the [operations manual](README.md). What happens to the **code and public data** if nobody maintains them is in the [handover plan](../handover.md#5-if-the-project-goes-unmaintained).

> **A proposal.** The periods are placeholders. Kamanau and its lawyers set them (open questions 15, 17 and 66). Shredding is not claimed to be legal deletion (open question 7).

## What starts the schedule
Any one of these, written down by the host's accountable person:
1. The host decides to end the project.
2. **Maintenance lapses:** for 90 days no maintainer or deputy answers, or no second custodian can be appointed.
3. The legal basis for holding the records ends (the lawyer says so).

Day 0 is the date of that written decision. **A legal hold stops the clock for what it covers** (open question 17). Write which records it covers and when it will be looked at again.

## The schedule

| By day | Step | Role | Done when |
|---|---|---|---|
| 0 | Written decision; lawyer lists holds; intake stops accepting reports (done in the intake tool, not Nancy) | host, lawyer | Decision filed |
| 7 | Verify ledger and anchors; anchor the head one last time; tell the second party holding copies what will happen | maintainer | Head recorded |
| 30 | Shred every record not under hold (below); `nancy shred replay`; verify | both custodians | Commands pass |
| 30 | Destroy **every** KEK copy and the key store, if nothing is under hold | both custodians | Both confirm in writing |
| 45 | Destroy every key store backup (the 30-day purge already removed older ones) | custodian | Backup destinations checked and empty |
| 60 | Destroy the payload store and its backups | maintainer | Checked |
| 90 | Delete the ledger, its backups and the second party's copy, **unless** the lawyer says to keep it and for how long | maintainer, second party | Written confirmation from each holder |
| 90 | Destroy or return the host; destroy scratch and drill copies; close accounts; delete host logs | maintainer | Checklist signed |
| 90 | Record of destruction filed with the host: dates, roles, final head, counts. No case ids, no content | host | Filed |

## Shredding every record
```bash
nancy ledger verify "$LEDGER" --anchors /off-site/copy
for f in "$KS"/*.key; do
  [ -e "$f" ] || continue
  b=$(basename "$f" .key)
  nancy shred record "$LEDGER" --keystore "$KS" --payloads "$PL" --kek "$KEK" \
    --record-id "${b%.*}:${b##*.}" --role custodian || echo "NOT SHREDDED: ${b%.*}:${b##*.}"
done
nancy shred replay "$LEDGER" --keystore "$KS" --payloads "$PL" --kek "$KEK"
ls "$KS"            # expect only *.shredded files and keystore.meta
nancy ledger verify "$LEDGER"
```
A key with no ledger entry cannot be shredded this way and is listed as `NOT SHREDDED`; destroying the key store and the KEK covers it. Records under hold: leave them out of the loop, keep the KEK and one key store, and record why.

## What outlives the schedule
- Anchored head hashes at time-stamp services and in Bitcoin: hashes only, and they cannot be recalled.
- The public repository, releases and the archived dataset: public sources and synthetic data only.
- Anything exported, copied or loaded into another tool. **Nancy cannot reach it.** List the known places and ask each holder to delete, in writing.
- The intake tool's reports and logs: its controller's duty, not covered here.

## What may be said afterwards
"The keys, salts and ciphertext of N records were destroyed on these dates; the KEK copies we know of were destroyed." Not that the data is gone everywhere, and not that this is deletion in law.
