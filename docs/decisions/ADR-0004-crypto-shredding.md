# ADR-0004: Crypto-shredding design

- **Status:** accepted (on merge of Patch 07)
- **Date:** 2026-12-01
- **Decided by:** maintainer, on review of the Patch 07 pull request. Drafted with AI assistance (see the PR).

## Context
Nancy tracks other parties' duties to delete personal data, so Nancy's own records must be deletable. The ledger cannot help: it is append-only and chained, so removing or editing an entry breaks every hash after it (ADR-0003). The way out is the one ADR-0003 already prepared: the ledger holds only a salted commitment to each record, never its content, so a record can be destroyed without touching the chain.

Crypto-shredding means destroying the key instead of the data: ciphertext that nobody can decrypt is, for our purposes, gone, including from copies we cannot reach. That last property is the reason for choosing it, and it is also where its limits lie (see "What this does not do").

## Options considered
- **Delete the payload file and nothing else.** Simple, and it fails against every copy: a backup, a snapshot, a synced folder or a copy-on-write filesystem keeps the plaintext. Rejected as the only mechanism, kept as belt and braces.
- **One key for the whole payload store, destroyed at the end.** Cheap, and it cannot delete one record. A reporter's withdrawal (data-protection design, section 6) is per record. Rejected.
- **Rewrite the ledger without the entry.** Breaks the chain, so every anchored head stops matching, which is the thing the ledger exists to prevent. Rejected.
- **A per-record key, with the ciphertext in its own store and the key wrapped by a master key.** Destroying one small file makes one record unreadable and touches nothing else. Chosen.
- **Put ciphertext in the ledger.** Would make the ledger confidential and impossible to publish or hand to an auditor, and a shredded record's ciphertext would stay in the chain for ever. Rejected (red line 2).

## Decision

### Per-record material
Each payload record gets, from the operating system's random source:

- `K_r`: a 256-bit data key.
- `S_r`: a 32-byte salt, used for the commitment and nothing else.

`K_r` is used for **one** encryption, ever. A record id never gets keys twice, not even after it is shredded (a marker file stays), so there is no second use of `K_r` to produce a repeated nonce.

### Commitment
```
payload_commitment = SHA-256("nancy:commit:v1\n" || S_r || canonical(payload))
```
as fixed by ADR-0003. This ADR adds no new hash. The ledger entry for a record holds this and nothing else about the content.

### Encryption
AES-256-GCM from the RustCrypto `aes-gcm` crate. No cipher is written in Nancy.

```
sealed = "NSL\x01" (4) || nonce (12) || ciphertext || tag (16)
nonce  = 12 fresh random bytes from the operating system, for every encryption
aad    = "nancy:payload:v1\n" || case_id (36 ASCII characters) || seq (8 bytes, big-endian)
```
The associated data is **not stored**; the reader rebuilds it from the record id it is reading. A ciphertext copied to another record, another case or another position therefore fails its tag check. The four-byte tag at the front names the format and version, so a later change can be told apart.

`seq` must be known before encrypting but is only certain once the ledger's lock is held. The ledger gained one method for this, `Ledger::append_committing`: it takes the lock, verifies the ledger, checks the clock, then calls a closure with the `seq` the entry will get, and appends the commitment the closure returns. Nothing else about appending changed. Without it, reading the head and appending would be two steps, and a second writer could take the `seq` in between.

Plaintexts are limited to 1 MiB. Payloads are small structured records (red line 2), and the limit also keeps a mistaken or hostile input from being read into memory.

### Key store
A directory (mode 0700). Each record's `K_r || S_r` (64 bytes) is sealed, with the same AES-256-GCM, under a **wrapping key derived from the KEK** with HKDF-SHA256 (RFC 5869), and stored as its own file `<case-id>.<seq>.key` (mode 0600).

```
wrap_key = HKDF-SHA256(ikm = KEK, salt = none, info = "nancy:keywrap:v1\n" || record_id, length = 32)
aad      = the same string as the HKDF info
```
- **One file per record, not one file for all.** Destroying a record means overwriting and removing its own small file. No other record's keys are rewritten, so a crash cannot corrupt them, and two processes working on different records cannot undo each other.
- **Per-record wrapping keys.** No two records are wrapped under the same key, and a key file copied onto another record's name does not unwrap.
- **HKDF, not a password KDF.** The KEK is 32 random bytes, so there is nothing to stretch. `argon2` is for a human passphrase; it becomes relevant if the KEK is ever derived from one.
- **`keystore.meta`** holds a fixed string sealed under a key derived from the KEK, so a wrong KEK is reported when the store is opened, not as a "damaged file" later.
- **A `.shredded` marker** is left when a record's keys are destroyed. It lets a read say "shredded" instead of "not found", and it stops the same record id from being given new keys.

### The KEK
In v0 a file of 32 random bytes, mode 0600, **outside the repository and kept apart from every backup of the key store** (red lines 15 and 16). Nancy refuses to read it if group or others can access it (Unix), refuses a file that is not exactly 32 bytes, and never overwrites an existing one: that would make everything it wraps unreadable. A KMS or hardware key is a later upgrade; the `Kek` type is the only place that would change.

### Payload store
A directory (mode 0700) of ciphertext files `<case-id>.<seq>.enc`, separate from the ledger and from the key store. It knows nothing about keys. A copy of it alone is unreadable.

### Shred
```
shred_record(id):
  1. read the ledger (verified); find the record's entry
  2. write the .shredded marker, then overwrite with zeros and remove the key file   (K_r and S_r)
  3. overwrite with zeros and remove the ciphertext file
  4. append a record_shredded entry whose payload_commitment is the record's commitment
```
- **Destroy first, record second.** If the process stops after step 3, the data is already unreadable and running the same command appends the missing event. The reverse order could leave a ledger claiming a shred that did not happen, which is the worse mistake.
- **Repeating is safe.** A second run changes nothing and says so.
- **The ledger is believed over the key store.** `read_payload` refuses a record the ledger says was shredded, even if a restored backup has put its key back.
- **`replay_shredded`** walks every `record_shredded` event and destroys again whatever is still present. It must be run after any restore (data-protection design, section 5).
- The `record_shredded` entry reuses the record's commitment. It names which record was shredded without adding a field to the entry (ADR-0003 fixes nine) and without revealing anything the ledger did not already hold. Without `S_r` the commitment cannot be tested against guesses.

### Reading
`read_payload` verifies the ledger, finds the entry, refuses if shredded, unwraps the keys, decrypts (tag check against the rebuilt associated data), parses the JSON, **recomputes the commitment and compares it with the ledger's**, and only then returns the payload. The commitment check is not redundant: AES-GCM does not commit to its key, so a ciphertext crafted to open under two keys would pass the tag check under either. The ledger's commitment is what ties the content to the record.

### Key material in memory and in output
`DataKey`, `Salt` and `Kek` implement `Zeroize` and `ZeroizeOnDrop`, wipe their bytes when dropped, and implement neither `Debug` nor `Display`, so a stray `{:?}` does not compile. A decrypted payload is held in a buffer that wipes itself. Error messages say what failed and never include a key, salt, nonce, plaintext or ciphertext byte (red line 11); tests plant marker strings and check they never come out. Wiping **reduces** the time key bytes sit in memory; it does not remove the risk (see the limits document).

### Interface
- Library: `nancy::shred` (`KeyStore`, `PayloadStore`, `append_with_payload`, `read_payload`, `shred_record`, `replay_shredded`).
- CLI: `nancy shred init | add | check | record | replay | demo`. A payload is read from a file or from standard input, never from a command-line argument (arguments show up in process listings and shell history). `check` prints the result and the length, never the content.

## What this does not do
Read [`docs/security/shredding-limits.md`](../security/shredding-limits.md); in short:

- **It is not legal deletion.** Whether destroying a key counts as deletion under Chilean law is open question 7. Nothing in Nancy may describe shredding as legal deletion until Kamanau's lawyers answer (red line 14).
- **It does not reach copies outside Nancy**: exports, screenshots, an analysis tool the records were loaded into.
- **Backups can resurrect keys.** The ledger's `record_shredded` events let a restore be repaired (`replay_shredded`), but a copy of a wrapped key plus the KEK that opens it is a copy of the record.
- **Overwriting is best effort.** On SSDs, journaling and copy-on-write filesystems, and with snapshots, old blocks may survive. The design relies on destroying the **key**, not on overwriting.
- **It does not protect against whoever holds the host and the KEK** before a record is shredded.
- **It does not rotate the KEK.** Procedure documented, not automated. *(Changed by [ADR-0016](ADR-0016-kek-rotation-and-handover-hardening.md), Patch 20: `nancy shred rotate-kek`.)*
- **It does not check for a legal hold** (open question 17). Whoever runs `nancy shred record` must.
- **The ledger still shows that a record existed**, its event type, role, time and (now meaningless) commitment, and that it was shredded.

## Consequences
- The ledger, the key store and the payload store are three things to keep, and they have different retention and backup rules (data-protection design, section 3).
- Losing the KEK makes every record that is not yet shredded unreadable. KEK escrow is a Patch 20 task *(drafted: [key management](../operations/key-management.md#the-escrow-copy))*.
- `Ledger` gained `append_committing` and `entries`, both additive. `append` and `append_at` behave as before.
- New dependencies, all RustCrypto: `aes-gcm`, `hkdf`, `zeroize`. `proptest` is added to `dev-dependencies` for the property tests.
- **Upgrade path.** The format tag lets a later version change the cipher or the layout. A key store holding a mix of versions is read by trying the version in the tag; re-wrapping under a new KEK is the same operation.
