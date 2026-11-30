# PATCH 07: Crypto-shredding

**Track:** LOI (design and demo) · **Estimate:** 1.5 days (+ up to 1.25 hours for optional add-ons C and D) · **Depends on:** 06 · **Branch:** `patch/07-shred`

## Goal
Show that a record can be destroyed while the ledger still verifies. A platform about erasure must not be un-erasable.

## Design
- Each record has its own data key `K_r` (256-bit random) and salt `S_r` (32 random bytes).
- The record's payload is encrypted with AES-256-GCM under `K_r` (12-byte random nonce; associated data = `case_id || seq`). Ciphertext goes in a **separate payload store**, not in the ledger.
- The ledger stores only `commitment = H(S_r || canonical(payload))`.
- `K_r` and `S_r` live in a key store, wrapped by a master key (KEK). In v0 the KEK is a file with mode 0600 outside the repo. A KMS or hardware key is a later upgrade.
- **Shred:** delete `K_r`, `S_r` and the ciphertext, then append a `record_shredded` event referencing the commitment. The chain stays valid because entries never contained content. Without `S_r`, the commitment cannot be brute-forced.

## Steps
1. ADR-0004: record this design, its assumptions and the list of things it does not do.
2. Module `src/shred/{mod,keystore,payloads,shred}.rs`:
   - `KeyStore::create(path, kek)`; `new_record_keys(case_id, seq)`; `get(record_id)`; `destroy(record_id)`.
   - `PayloadStore::put(record_id, ciphertext)`, `get`, `delete`.
   - Use the RustCrypto `aes-gcm` crate and a KDF (`hkdf`, or `argon2` for passphrases) to wrap keys. Never write your own cipher. Hold key material in types that implement `zeroize::Zeroize` (and `ZeroizeOnDrop`) so it is wiped from memory when dropped; document that this reduces, but does not eliminate, in-memory exposure.
3. Integrate with the ledger: a helper `append_with_payload(ledger, keystore, payloads, case_id, event, role, payload)` that encrypts, stores, commits and appends in one step, and a `read_payload(...)` that decrypts and re-checks the commitment.
4. Implement `shred_record(...)`: destroy key and salt, delete ciphertext, overwrite where the filesystem allows (document the limits of overwriting on SSDs and journaling filesystems), append `record_shredded`.
5. CLI: `nancy shred demo` (synthetic data end to end), `nancy shred record PATH --record-id ...`.
6. Document the unresolved issues in `docs/security/shredding-limits.md`:
   - Backups of the key store or payload store can resurrect keys. Policy: key store backups follow a short retention and a purge procedure.
   - KEK rotation and compromise.
   - Whether this is "deletion" in law is a **legal question for Kamanau** (open question 7). Until answered, do not describe shredding as legal deletion anywhere.
   - Copies outside Nancy (exports, screenshots) are out of scope.
7. Demo script `examples/shred_demo.sh`: create a synthetic ledger with five records, shred record 3, show `nancy ledger verify` still passes, show reading record 3 fails with "shredded", show the other records still decrypt.

## Add-ons carried over from Patch 06 (optional, cut early)

- **Add-on C (property tests, about 1 hour).** With `proptest` already in `[dev-dependencies]`, write `tests/shred_props.rs`. For random synthetic payloads, `case_id` and `seq`: encrypt then decrypt returns the payload; flipping any single bit of the ciphertext, nonce, tag or associated data makes decryption fail; after `shred_record`, no read returns plaintext; shredding record `i` leaves every other record readable. Proptest prints failing inputs, so inputs must be synthetic payloads and ids only. Key bytes come from the code under test and never from a test input (red line 11).
- **Add-on D (demo, about 15 minutes).** End `examples/shred_demo.sh` with a `PASS:` line, make it exit non-zero if a read after shredding still succeeds, and add one line to `examples/demo_all.sh`.

Add-on acceptance (does not block the patch):
- [ ] The shred properties pass in CI in under a minute
- [ ] `make demo` includes the shred demo and fails if shredding stops working

## Deliverables
ADR-0004, shred package, CLI, demo script, limits doc, tests.

## Acceptance checklist
- [ ] After shredding, the ciphertext cannot be decrypted (key is gone) and reads fail clearly
- [ ] `nancy ledger verify` passes after shredding
- [ ] Other records are unaffected
- [ ] Wrong key or modified ciphertext is rejected (GCM tag failure)
- [ ] Limits doc written and does not claim legal deletion

## Tests to write
Round trip; shred then read; shred twice (idempotent with clear message); tampered ciphertext; wrong associated data; commitment mismatch detection.

## Commit and PR
`feat(shred): per-record keys and crypto-shredding demo`.

## Pitfalls
- Reusing a nonce with the same key. Use a fresh random nonce per encryption.
- Logging key material or payloads in tests or error messages.
- Committing the demo keystore (gitignored; check `git status`).

## If you are stuck
Describe the failing step and paste test output with no real data.
