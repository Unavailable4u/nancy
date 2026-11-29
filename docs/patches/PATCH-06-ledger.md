# PATCH 06: Hash-chained case ledger

**Track:** LOI · **Estimate:** 2 days · **Depends on:** 00, 03 · **Branch:** `patch/06-ledger`

## Goal
An append-only, tamper-evident log of case events that stores commitments, not content, with a one-command verifier.

## Why it matters
GlobaLeaks' audit log is a plain table without hash linkage (verify this in Patch 01). A tamper-evident record of "who did what, when" is useful to lawyers and checkable by anyone.

## Fixed decisions
- Format v1: JSON Lines file, one entry per line.
- Entry fields: `v` (1), `seq` (0, 1, 2...), `ts` (UTC, RFC 3339, seconds), `case_id` (opaque random UUID4, never derived from intake receipts), `event_type`, `actor_role`, `payload_commitment` (hex), `prev_hash` (hex), `entry_hash` (hex).
- `payload_commitment = SHA-256("nancy:commit:v1\n" || salt || canonical(payload))`, with a 32-byte random salt held by the key store (Patch 07), so low-entropy payloads cannot be brute-forced.
- `entry_hash = SHA-256("nancy:ledger:v1\n" || canonical(entry without entry_hash))`.
- Canonical form for v1: UTF-8 JSON, sorted keys, no whitespace, integers only (no floats). Upgrade path: RFC 8785 (JCS) later. Record this choice in ADR-0003.
- Genesis entry: `seq=0`, `prev_hash` = 64 zeros, `event_type="ledger_initialised"`.
- Event types (from the taxonomy's lifecycle): `reported`, `triaged`, `promoted`, `legal_route_chosen`, `request_sent`, `response_received`, `order_issued`, `attestation_received`, `challenge_run`, `record_shredded`, `closed`.
- Actor roles are roles, not names: `recipient`, `custodian`, `lawyer`, `maintainer`, `system`.

## Steps
1. Write `docs/decisions/ADR-0003-ledger-format.md` with the fixed decisions above and the reasoning.
2. Module layout: `src/ledger/{mod,canonical,entry,store,verify}.rs`, tests in `tests/ledger_*.rs`.
3. `canonical.rs`: `canonical(value: &serde_json::Value) -> Result<Vec<u8>, CanonError>`; reject floats, NaN, non-string keys. Test with fixed vectors (write 3 vectors by hand, check by an independent method such as `jq -cS`).
4. `entry.rs`: build entries, compute hashes (`sha2`), validate field types, model `event_type` as a Rust `enum` so invalid values cannot be constructed.
5. `store.rs`: `Ledger::init(path)`, `append(case_id, event_type, actor_role, payload_commitment)`, `head()`. Use file locking (`std::fs::File::lock`, which needs Rust 1.89+, so raise `rust-version` in `Cargo.toml`, or the `fs4` crate) and `File::sync_all` after each append. Refuse to append if verification of the last entry fails.
6. `verify.rs`: walk the file and check: valid JSON per line; `seq` contiguous from 0; `prev_hash` links; `entry_hash` recomputes; timestamps non-decreasing; event types valid. Return a structured report with the first error and its `seq`.
7. CLI group `nancy ledger`:
   - `init PATH`
   - `append PATH --case-id ... --event ... --role ... --commitment HEX`
   - `verify PATH` (exit 0 ok, exit 1 with message)
   - `head PATH` (print `seq` and `entry_hash`, which you publish or anchor)
8. Tamper tests (these are the point of the patch):
   - change any byte in an entry
   - delete a middle entry
   - reorder two entries
   - duplicate an entry
   - truncate the tail (verification **passes**; this is expected, which is why heads must be anchored externally, see Patch 14)
   Write a doc section "What the ledger does and does not prove", including the truncation limit and what anchoring fixes.
9. Add an `examples/ledger_demo.sh` that builds a synthetic ledger, verifies it, tampers with it and shows verification failing.

## Deliverables
ADR-0003, ledger package, CLI, tests, demo script, "does and does not prove" doc.

## Acceptance checklist
- [ ] All four tamper tests are detected, with a clear message
- [ ] The truncation limitation is tested and documented
- [ ] Canonical vectors match an independent implementation
- [ ] Concurrent appends from two processes do not corrupt the file (test with threads or processes)
- [ ] The ledger holds no personal data or content, only commitments and metadata

## Tests to write
As above, plus: wrong `prev_hash`; non-contiguous `seq`; invalid event type; float in payload rejected; time going backwards flagged.

## Commit and PR
`feat(ledger): hash-chained ledger with verifier`.

## Pitfalls
- Using the same salt for all records. Salts must be per record.
- Putting a human name, email or receipt in `actor_role` or `case_id`.
- Claiming "immutable". Say tamper-evident.

## If you are stuck
Paste your canonical function and the three vectors, or the failing tamper test.
