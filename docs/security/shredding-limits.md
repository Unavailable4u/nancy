# What crypto-shredding does and does not do

This page is written for a custodian, a lawyer or a funder who needs to know what `nancy shred record` really achieves. It goes with [ADR-0004](../decisions/ADR-0004-crypto-shredding.md) (the design) and the [threat model](threat-model.md) (I6, and the list of what Nancy cannot say).

## In one paragraph
`nancy shred record` destroys the one key, the one salt and the one ciphertext that make a record readable, and then writes a `record_shredded` event to the ledger. After that, **this installation of Nancy** cannot read the record, and the ledger still verifies. That is all it claims. It is **not legal deletion**: whether destroying a key counts as deletion under Chilean law, or under any other law, is open question 7 and has not been answered by a lawyer. Do not describe a shred to a court, a regulator, a counterparty or a reporter as a deletion in law.

## What a shred does
| After `nancy shred record` | Is it true? |
|---|---|
| The record's data key and salt files are overwritten with zeros and removed | Yes, on the filesystem Nancy was given. See "Overwriting" below |
| The record's ciphertext file is overwritten and removed | Same |
| A `.shredded` marker stays, so the record id is never given new keys | Yes |
| `nancy shred check` on that record says it was shredded | Yes. The ledger is believed over the key store, so this holds even if a restore brings a key file back |
| The ledger still verifies | Yes. Entries only ever held a salted commitment, never content |
| Every other record still decrypts | Yes. Each record has its own key |
| Running the shred again changes nothing | Yes. It says so and appends nothing |

## What a shred does not do

### It is not legal deletion
Open question 7. Until Kamanau's lawyers answer it, call the operation "crypto-shredding" and describe what was destroyed. Never say "deleted in law", "erased for legal purposes" or anything that promises a legal result. Red line 14 and `scripts/claims-lint.sh` guard the wording in this repository, but they cannot guard what someone says in an email.

### It does not reach copies outside Nancy
Nancy cannot destroy:
- an export, a screenshot, a printout, a message that quoted the record;
- a copy loaded into another tool (for example an analysis tool; open question 22);
- anything a person remembers or wrote down.

Shredding a record in Nancy and leaving a copy elsewhere leaves the record in existence.

### Backups can bring a key back
A restored backup of the key store contains the wrapped keys it held on the day it was taken. Anyone who also has the KEK that opens them has the record, shredded or not.

What Nancy does about it:
- Reading is refused for any record the ledger says was shredded, so a restored key file does not make Nancy show the record again.
- `nancy shred replay` reads every `record_shredded` event and destroys again whatever the restore put back. **Run it after every restore, before anything else uses the stores.**
- Key store backups are short-lived (30 days at most is the proposal in the data protection design), kept apart from payload backups and from the KEK, and purged on schedule.

What it cannot do: reach a backup copy that nobody restores. If such a copy of the wrapped key **and** a copy of the KEK that opened it both survive, the record survives. **Rotating the KEK** after a shred (`nancy shred rotate-kek`, [key management](../operations/key-management.md#rotating-the-kek)), then **destroying** the old KEK and every backup of the old key store, is what closes that gap. Nancy does the re-wrapping; a person does the destroying. Rotation does not change record keys, so it takes nothing back from someone who already holds an old KEK and an old copy of the key store.

### Overwriting is best effort
Zeroing a file before removing it helps on a plain disk. It does little or nothing on:
- solid-state drives, which remap blocks and keep the old ones until they are reused or trimmed;
- journaling and copy-on-write filesystems (ext4 with a data journal, btrfs, ZFS, APFS), which may keep an earlier version of the blocks;
- filesystems with snapshots, and virtual disks, network volumes and cloud block storage, where the layer below Nancy keeps its own copies;
- anything a backup or sync tool copied while the file existed.

The design does not rely on overwriting. It relies on the **key** having been wrapped under a KEK that Nancy keeps elsewhere, and on the ciphertext being unreadable without that key. If the old blocks of a key file survive and the KEK also survives, the record is readable. Plan the storage so that this combination cannot happen (see "Operating it").

### Key bytes can stay in memory
`DataKey`, `Salt` and `Kek` wipe their bytes when dropped, and a decrypted payload is held in a buffer that wipes itself. That shortens the time the bytes exist. It does not remove the risk: a copy may exist in a register, a swap file, a core dump or a hibernation image, and the compiler or the operating system may have copied the bytes before Nancy could wipe them. Turn off core dumps and use encrypted swap on any machine that holds the KEK.

### It does not stop whoever has the host and the KEK
Before a record is shredded, anyone who controls the machine and can read the KEK file can read the record. The v0 KEK is a plain file (mode 0600, checked on load). A KMS or a hardware token is a later upgrade.

### It does not check for a legal hold
Nancy exists to track other parties' duties to delete. A case may be under a duty to **preserve** (open question 17), and destroying its records could then be treated as destroying evidence. Patch 07 has no hold event and does not check. **The person who runs `nancy shred record` must check first**, and the lawyer role should be asked when in doubt.

### The ledger still shows that a record existed
It keeps the record's event type, role, time, its salted commitment, and the later `record_shredded` event. Without the destroyed salt the commitment cannot be tested against guesses of the content, but the fact that a record existed, when, and that it was shredded stays public wherever the ledger is public, and stays in every copy of the ledger anyone holds, including any head hash that was anchored.

### It is not a way to hide that something happened
Shredding is recorded on purpose. A shred cannot be done quietly, and Nancy offers no option to do so.

### It cannot prove the destruction to a third party
The ledger shows that Nancy **recorded** a shred. A third party who wants to know that the key is gone must trust the custodian's statement and the way the host is run. This is the same position as any deletion attestation (an attested and challenged claim, not a verified one).

## Operating it
Short rules, so the properties above hold:

1. **Keep the KEK apart.** A different directory, preferably a different machine or a hardware token, never in a backup that holds the key store or the payload store (red lines 15 and 16). Mode 0600; Nancy refuses a more open file.
2. **Back up the three stores separately**: ledger, key store, payload store. Key store backups are short-lived; payload store backups may live longer, because they are unreadable without keys.
3. **After any restore, run `nancy shred replay`** with the ledger, then check the result.
4. **Check for a legal hold before shredding.**
5. **After shredding records whose keys were ever backed up**, [rotate the KEK](../operations/key-management.md#rotating-the-kek) on the schedule the lawyer and custodian agree, and destroy the old KEK and the old backups.
6. **Use a storage layer that fits.** An encrypted volume whose key is destroyed with the record set is better than a disk with snapshots nobody controls.
7. **Never commit a keystore, a payload store or a KEK**, not even a demo one. The demo (`examples/shred_demo.sh`) works in a temporary directory and deletes it on exit; the repository's file-name check rejects stray key and payload files.
8. **Do not put key material, plaintext or ciphertext in logs, tickets, chat or shell history.** `nancy shred add` reads the payload from a file or standard input, not from an argument, for that reason.

## What the tests check
- A round trip: add, read, the same payload comes back and matches its commitment.
- Shred, then read: the read says "shredded", the ledger verifies, the other records still read.
- Shred twice: the second run changes nothing.
- A tampered ciphertext fails.
- Wrong associated data (the same ciphertext moved to another record) fails.
- A ciphertext that opens but does not match the ledger's commitment is refused.
- A restored key file does not make a shredded record readable, and `replay` destroys it again.
- Property tests over random payloads and record ids: round trip, any flipped bit of the sealed value or of the associated data fails, the associated data names exactly one record, shredding one record leaves the rest readable, and equal payloads do not look equal in the ledger.
- No key, salt, nonce, plaintext or ciphertext marker appears in any error message or CLI output.

## What we can say, and what we cannot
**We can say:** the key, salt and ciphertext for record R were destroyed on this installation at this time; the ledger records that; the ledger still verifies.

**We cannot say:** that the data is irreversibly gone; that no copy exists anywhere; that the shred counts as deletion in law; that it protects against someone with the host and the KEK; or that we have verified a counterparty's deletion.
