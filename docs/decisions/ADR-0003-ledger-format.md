# ADR-0003: Ledger format

- **Status:** accepted (on merge of Patch 06)
- **Date:** 2026-12-01
- **Decided by:** maintainer, on review of the Patch 06 pull request. Drafted with AI assistance (see the PR).

## Context
Nancy needs a record of "who did what, when" in a case that lawyers can rely on and outsiders can check. GlobaLeaks' own audit log is a plain table without hash linkage (verify in Patch 01 notes). The record must hold commitments and metadata only: no names, no free text, no receipts, no evidence (red lines 2, 3, 9, 10).

The file format, not the language, is the contract (ADR-0005). Anyone should be able to write a checker from this page alone.

## Options considered
- **A database table with hash columns.** Easy to query, hard to hand to an auditor, and a database admin can rewrite it without leaving a trace in the file. Rejected.
- **JSON Lines, one entry per line, each carrying the hash of the one before.** A plain file that can be copied, diffed, checked with standard tools and published as a head hash. Chosen.
- **Merkle tree or signed log (Certificate Transparency style).** Better proofs and cheap partial verification, more machinery. Deferred: Patch 14 adds external anchoring, which covers the main gap of a chain (see "Limits").
- **Full RFC 8785 (JCS) canonical JSON from day one.** Rejected for v1 to keep the first implementation small and checkable by hand, with a written upgrade path (below).

## Decision

### File
JSON Lines. **Each stored line is exactly `canonical(entry)` followed by one `\n`, including the `entry_hash` field, and the file ends with exactly one `\n`.** No blank lines, no carriage returns, no byte-order mark. Because of this rule, changing any single byte of the file is detectable: a change the JSON parser would ignore (whitespace, key order, an upper-case hex digit) still fails the comparison with the canonical form.

The file is created with mode `0600` on Unix. It holds no content, but the pattern of events is confidential (see `docs/security/data-protection-design.md`).

### Entry
Exactly these nine fields, no others:

| Field | Type | Rule |
|---|---|---|
| `v` | integer | `1` |
| `seq` | integer | 0, 1, 2, ...; equals the entry's line number |
| `ts` | string | UTC, `YYYY-MM-DDTHH:MM:SSZ`; a real calendar date and time; years 0000 to 9999; no offset, no fraction, no leap second (`:60`) |
| `case_id` | string | lowercase UUID version 4 (36 characters, version nibble `4`, variant `8`, `9`, `a` or `b`); opaque and random; never derived from an intake receipt, report id or anything else (red line 9) |
| `event_type` | string | one of the event types below |
| `actor_role` | string | one of the roles below; a role, never a name |
| `payload_commitment` | string | 64 lowercase hex characters |
| `prev_hash` | string | 64 lowercase hex characters; the previous entry's `entry_hash` |
| `entry_hash` | string | 64 lowercase hex characters |

Event types (the case lifecycle from the taxonomy): `ledger_initialised` (genesis only), `reported`, `triaged`, `promoted`, `legal_route_chosen`, `request_sent`, `response_received`, `order_issued`, `attestation_received`, `challenge_run`, `record_shredded`, `closed`, and since Patch 19 `export_approved`.

Actor roles: `recipient`, `custodian`, `lawyer`, `maintainer`, `system`.

### Hashes
```
entry_hash         = SHA-256("nancy:ledger:v1\n" || canonical(entry without entry_hash))
payload_commitment = SHA-256("nancy:commit:v1\n" || salt || canonical(payload))
```
`salt` is 32 random bytes, **fresh for every record**, held by the key store (Patch 07), never written to the ledger. With one shared salt, equal payloads would show equal commitments and likely payloads could be tested against them. The two domain strings keep a commitment from ever being valid as an entry hash and the reverse.

### Canonical form, version 1
- UTF-8, no whitespace between tokens.
- Object keys sorted by their UTF-8 bytes (which is code point order).
- Strings: escape `"` as `\"`, `\` as `\\`, and the control characters as `\b`, `\f`, `\n`, `\r`, `\t`; any other character below U+0020 as `\u00xx` with **lowercase** hex. Every other character, including U+007F and non-ASCII, is written as is.
- Numbers: integers only, plain decimal, with no leading zeros, no `+`, no exponent. **Range: -(2^53 - 1) to 2^53 - 1.** `-0` is refused. This range is the one on which v1 and JCS write the same bytes, which keeps the upgrade path open.
- Refused: any number with a fraction or exponent (so `1.0` and `1e2` too), `NaN`, `Infinity`, integers outside the range, nesting deeper than 64 levels.
- Duplicate keys in a JSON text collapse to the last one in common parsers. The verifier therefore compares each stored line with the canonical form of what it parsed, which turns a duplicate-key line into an error instead of an ambiguity.

Canonicalisation errors say what rule failed and never quote a key or value (red line 11).

### Genesis
`seq = 0`, `prev_hash` = 64 zeros, `event_type = ledger_initialised`, `actor_role = system`, `payload_commitment` = 64 zeros (there is no payload). Its `case_id` is a fresh random UUID that names the ledger itself. `ledger_initialised` appears at `seq` 0 and nowhere else.

### Verification
A ledger is valid when, for every line `i` counting from 0, all of these hold. The first failure is reported as `seq i: <problem>`:
1. The file is not empty and ends with `\n`.
2. The line is valid UTF-8 and valid JSON, an object with exactly the nine fields.
3. The line equals `canonical(parsed entry)` byte for byte.
4. `v` is `1`, `seq` equals `i`, `ts` is valid, `case_id`, `event_type`, `actor_role` and the three hash fields are valid for their types.
5. `ts` is not earlier than the previous entry's (equal is allowed).
6. `ledger_initialised` if and only if `i = 0`, and the genesis commitment is all zeros.
7. `prev_hash` equals the previous `entry_hash` (64 zeros for `i = 0`).
8. `entry_hash` equals the recomputed hash.

### Appending
Under an exclusive file lock (`File::lock`, Rust 1.89), the whole ledger is verified, then one line is written and `sync_all` is called. The append is refused, and the file is left as it was, if the ledger does not verify, if the event is `ledger_initialised`, or if the clock reads earlier than the last entry.

- **The clock is read after the lock is taken**, so timestamps follow the order of the appends. Reading it first lets a writer that waited for the lock stamp an entry earlier than the one just written. A test with concurrent appenders found exactly this during Patch 06.
- The guide asked for verification of the last entry. Verifying all of it costs time in proportion to the ledger's length, which is milliseconds for a case ledger, and keeps one code path (the verifier) in charge of what a good ledger is. A tail-only fast path can be added later without changing the format.
- If the write fails part way, the file is cut back to its earlier length so a half line cannot make the ledger fail verification.

### Command line
`nancy ledger init | append | verify | head`, as in the patch. One addition: `nancy ledger new-case-id` prints a fresh random UUID version 4, so that operators and the demo have a way to mint ids that does not involve making one up or deriving one. `head` verifies the whole ledger first and prints nothing for a ledger that does not verify, because the head is the value to publish.

### Upgrade path to RFC 8785 (JCS)
`v` is the format version and both domain strings carry it. A later version changes the canonical form and the domain strings together. Known differences to handle at that point:
- JCS sorts keys by UTF-16 code units, v1 by UTF-8 bytes. They differ only for keys containing characters above U+FFFF. All v1 entry keys are ASCII, so entries are unaffected; a payload with such keys would commit to different bytes. A shared vector (`key-order-is-code-point-order`) pins the v1 behaviour.
- JCS writes numbers the way ECMAScript does. For integers in the v1 range the output is identical.

## Independent verifier
`scripts/verify_ledger.py` (standard library only, a test oracle and not a shipped tool) was written from this page. `scripts/differential_check.py` builds a ledger with `nancy`, makes about 14,000 damaged copies (every byte replaced by five different values, each entry deleted, each neighbouring pair swapped, each entry duplicated, every truncation length) and fails if the two verifiers disagree on pass or fail, or if anything but a cut at an entry boundary passes. Both verifiers also pass `tests/vectors/ledger-v1.json`, whose expected values were produced by the Python code and checked with `jq -cS` and `sha256sum`.

Results of the first run, as the add-on asks:
- **Disagreements between the two verifiers on the damaged copies: none**, including on which entry is reported first.
- **Rules the guide's reference sketch lacked, found by reading it against this page, and added to the oracle:** calendar validity of `ts`; the `case_id` shape; the all-zero genesis commitment; refusing `-0` and integers outside the range. The damaged-copy run cannot reach these, because any changed byte already breaks the entry hash; they are covered by the forged-entry tests in `tests/ledger_verify.rs` (an entry with a correct hash that breaks exactly one rule) and by the vectors.
- **Bug in the first draft of the Rust store, found by the concurrency test:** the clock was read before the lock (see "Appending").

## Limits
Stated again in `docs/security/ledger-guarantees.md`, which is the text to quote:
- Cutting entries off the end is **not** detected by the file alone. The head hash must be published or anchored elsewhere (Patch 14).
- A hash chain shows consistency, not authorship. Someone who can rewrite the whole file can rewrite every later hash as well. A head published earlier is what exposes that.
- `ts` is the host clock's reading. The verifier checks that it does not go backwards, not that it is true.
- `actor_role` is a label, not an authenticated identity. No signatures in v1.

## Consequences
- Red line enforcement notes for lines 2, 3, 9, 11 and 16 are updated to say what Patch 06 now checks. The lines themselves are unchanged.
- `sha2` and `getrandom` become normal dependencies (both `MIT OR Apache-2.0`). `getrandom` is the only way a `CaseId` is created, so an id cannot be derived from a receipt (red line 9). Reading an existing id checks its shape only; a shape check cannot show that an id was random, so that part stays a review item.
- `*.ledger.jsonl` is added to `.gitignore` and to the forbidden-files check (red line 16). `tests/vectors/ledger-v1.json` holds vectors, not a ledger.
- Patch 07 supplies the salts and the key store; until then a commitment is built by the caller with `payload_commitment(salt, payload)`.
- Patch 14 adds anchoring. Until then, "publish the head somewhere else" is a manual step.
- **Update (Patch 14, [ADR-0010](ADR-0010-evidence-receipts-and-anchoring.md)).** `nancy ledger anchor` stamps a three-line statement naming the head (`seq` and `entry_hash`) and keeps the proof in `<ledger>.anchors/`; `nancy ledger verify` then fails if the ledger ends before an anchored entry or holds a different entry at its position. The ledger **format is unchanged** (no new event type, no new field); anchors live beside the file, not in it. The limits above still hold for entries after the latest anchor, and for an anchors folder that was itself replaced (use `--ca-file` and an off-site copy).
- **Update (Patch 19, [ADR-0015](ADR-0015-export.md)).** One event type is added: `export_approved`. It is not a lifecycle step. `v` stays `1`; a verifier from before Patch 19 rejects a ledger that holds it.
