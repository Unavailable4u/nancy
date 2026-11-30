# PATCH 06: Hash-chained case ledger

**Track:** LOI · **Estimate:** 2 days (+ up to 6 hours for optional add-ons B, C and D) · **Depends on:** 00, 03 · **Branch:** `patch/06-ledger`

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

## Add-on B: a second, independent verifier (optional, about 3 hours; the most useful add-on)

**Why:** Nancy's design rule is that every integrity claim comes with a way to check it. A verifier written from the same code can share the same bug. A second implementation, written from ADR-0003 alone, turns "anyone can check this ledger" into a tested statement. It is also a stronger way to meet the acceptance item "Canonical vectors match an independent implementation".

Decide first, and record it in ADR-0003: **each stored line is exactly `canonical(entry)` followed by `\n`, including the `entry_hash` field, and the file ends with exactly one `\n`.** Then any single changed byte is detectable and both verifiers can be strict.

1. Write `scripts/verify_ledger.py` from ADR-0003. Use the standard library only, so it adds nothing to install or to the licence list. It is a test oracle, not a shipped tool. You can write it yourself or start from the reference sketch at the end of this add-on. Read the sketch line by line against the ADR first; if you cannot explain a line, do not merge it.
2. Write `scripts/differential_check.py` (about 40 lines). It builds a valid ledger with `nancy`, then in a temp directory makes mutated copies: every single-byte substitution, a deleted middle entry, two reordered entries, a duplicated entry, a truncated tail. It runs `nancy ledger verify` on each and calls `check()` imported from `verify_ledger.py` (no second process). It fails if the two disagree on pass or fail, or if anything except tail truncation passes. A ledger of six entries gives a few thousand mutations and takes seconds.
3. Commit `tests/vectors/ledger-v1.json` with the vectors a third party needs: the canonical-form cases from step 3 of this patch (input and expected bytes) and two fixed entry bodies with their expected `entry_hash`. Both implementations test against this file. Do **not** commit a whole ledger file as a fixture: red line 16 says no ledgers in git. Generate the full ledger in CI or in the demo instead.
4. Run the differential check in CI. Add one line to the README: "To check a Nancy ledger without trusting our code: `python3 scripts/verify_ledger.py FILE`."
5. Where the two verifiers disagree, decide which one is right, fix it, and note the reason in ADR-0003.

Add-on acceptance (does not block the patch):
- [ ] Both verifiers pass the committed vectors
- [ ] Every single-byte substitution is rejected by both; if the reported `seq` differs, you understand why
- [ ] Delete, reorder and duplicate are rejected by both; tail truncation passes both (the documented limit)
- [ ] Disagreements found, if any, are written down with their fix

### Reference sketch for `scripts/verify_ledger.py`

Written from the field list and hash rules in this patch's Fixed decisions, and run on a synthetic ledger: all 7,000 single-byte substitutions were rejected, and tail truncation passed, as expected. It has not been run against your Rust output, which is the point of step 2. Adjust it if ADR-0003 changes a rule.

```python
#!/usr/bin/env python3
"""Independent check of a Nancy ledger v1 file (ADR-0003). Test oracle only; standard library only.
Usage: verify_ledger.py FILE      exit 0 = ok, exit 1 = first error printed as "seq N: problem"."""
import hashlib, json, re, sys

EVENTS = {"ledger_initialised", "reported", "triaged", "promoted", "legal_route_chosen", "request_sent",
          "response_received", "order_issued", "attestation_received", "challenge_run",
          "record_shredded", "closed"}
ROLES = {"recipient", "custodian", "lawyer", "maintainer", "system"}
KEYS = {"v", "seq", "ts", "case_id", "event_type", "actor_role", "payload_commitment", "prev_hash", "entry_hash"}
HEX64 = re.compile(r"^[0-9a-f]{64}$")
TS = re.compile(r"^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$")

def _no(x):  # integers only: refuse floats and NaN/Infinity
    raise ValueError("floats are not allowed")

def canon(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")

def check(raw):
    """Return (None, n_entries, head) if valid, else (seq, message, None)."""
    lines = raw.split(b"\n")
    if lines.pop() != b"":
        return 0, "file must end with exactly one newline", None
    if not lines:
        return 0, "empty ledger: no genesis entry", None
    prev, last_ts, head = "0" * 64, "", ""
    for i, line in enumerate(lines):
        try:
            e = json.loads(line.decode("utf-8"), parse_float=_no, parse_constant=_no)
        except (ValueError, UnicodeDecodeError) as ex:
            return i, f"not valid JSON: {ex}", None
        if not isinstance(e, dict) or set(e) != KEYS:
            return i, "wrong set of fields", None
        if canon(e) != line:
            return i, "line is not the canonical form of its entry", None
        if e["v"] != 1 or type(e["v"]) is not int:
            return i, "unsupported version", None
        if e["seq"] != i or type(e["seq"]) is not int:
            return i, "seq not contiguous", None
        if not (isinstance(e["ts"], str) and TS.match(e["ts"])) or e["ts"] < last_ts:
            return i, "bad or decreasing timestamp", None
        if e["event_type"] not in EVENTS or (e["event_type"] == "ledger_initialised") != (i == 0):
            return i, "bad event type", None
        if e["actor_role"] not in ROLES:
            return i, "bad actor role", None
        if not all(isinstance(e[k], str) and HEX64.match(e[k]) for k in ("payload_commitment", "prev_hash", "entry_hash")):
            return i, "hash field is not 64 lowercase hex characters", None
        if e["prev_hash"] != prev:
            return i, "prev_hash does not link to the previous entry", None
        body = {k: v for k, v in e.items() if k != "entry_hash"}
        if hashlib.sha256(b"nancy:ledger:v1\n" + canon(body)).hexdigest() != e["entry_hash"]:
            return i, "entry_hash does not recompute", None
        prev, last_ts, head = e["entry_hash"], e["ts"], e["entry_hash"]
    return None, len(lines), head

if __name__ == "__main__":
    seq, msg, head = check(open(sys.argv[1], "rb").read())
    if seq is None:
        print(f"OK: {msg} entries, head {head}")
    else:
        print(f"seq {seq}: {msg}")
        sys.exit(1)
```

## Add-on C: property-based tests (optional, about 2 hours, cut early)

**Why:** hand-written tamper tests only cover the cases you thought of. `proptest` generates hundreds of random ledgers and mutations and shrinks any failure to a small example. It is a dev-dependency, so it never ships. Add it under `[dev-dependencies]` and regenerate the licence list (`scripts/third-party-licenses.sh`).

Write `tests/ledger_props.rs` with these properties:
1. Any random sequence of valid appends verifies.
2. `canonical(parse(canonical(v))) == canonical(v)`, and the key order of the input never changes the output.
3. Any single-byte substitution in a valid ledger file is rejected. This holds only with the strict-line rule from Add-on B. Without it, the test will show you which bytes the verifier ignores; decide, and record the decision in ADR-0003.
4. Dropping the last `k` entries still verifies (the documented truncation limit, now pinned by a test).
5. After the last entry is tampered with, `append` refuses to write (Fixed decisions).

Use `ProptestConfig::with_cases(256)` so CI stays under a minute. If proptest writes `proptest-regressions/` files, commit them; they hold synthetic seeds and keep old failures from coming back.

Add-on acceptance (does not block the patch):
- [ ] All five properties pass in CI in under a minute
- [ ] You tried breaking the verifier on purpose and a property caught it

## Add-on D: start the one-command demo now (optional, about 1 hour, saves time in Patch 10)

**Why:** Patch 10 asks for `examples/demo_all.sh`. If it starts when the first demo exists, a broken demo shows up around Dec 10, not on the day you must write the LOI. This add-on only prepares the script; Patch 10 still finishes and checks it.

1. Make each demo script (`examples/ledger_demo.sh`, later `shred_demo.sh`) do two things: end with one line `PASS: <what it showed>`, and exit non-zero if any step does something unexpected. The tamper step must **fail** verification, so assert that:
   ```bash
   if nancy ledger verify "$tmp/tampered.jsonl"; then echo "FAIL: tampering was not detected"; exit 1; fi
   ```
2. Write demo output, ledgers and keys to `tmp=$(mktemp -d)`, never into the repository, and never print key bytes or payloads (red line 11).
3. Create `examples/demo_all.sh`, which runs the demos that exist so far and prints their `PASS:` lines, and add `make demo`. Patches 07 and 08 add one line each.
4. Add a `demo` job to CI that runs `make demo` on every pull request. A demo nothing runs will rot.

Add-on acceptance (does not block the patch):
- [ ] `make demo` passes on a fresh clone and prints one `PASS:` line per demo
- [ ] Breaking the verifier on purpose makes `make demo` fail
- [ ] CI runs the demo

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
