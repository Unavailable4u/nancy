#!/usr/bin/env python3
"""Independent check of a Nancy ledger v1 file (ADR-0003). Test oracle only; standard library only.

Written from ADR-0003 and not from the Rust code, so a bug in one is unlikely to be a bug in the
other. To check a Nancy ledger without trusting our code:  python3 scripts/verify_ledger.py FILE

    verify_ledger.py FILE                  exit 0 = ok, exit 1 = first error printed as "seq N: problem"
    verify_ledger.py --vectors VECTORS     check this implementation against tests/vectors/ledger-v1.json
"""
import hashlib
import json
import re
import sys

EVENTS = {"ledger_initialised", "reported", "triaged", "promoted", "legal_route_chosen", "request_sent",
          "response_received", "order_issued", "attestation_received", "challenge_run",
          "record_shredded", "closed", "export_approved"}
ROLES = {"recipient", "custodian", "lawyer", "maintainer", "system"}
KEYS = {"v", "seq", "ts", "case_id", "event_type", "actor_role", "payload_commitment", "prev_hash", "entry_hash"}
HEX64 = re.compile(r"^[0-9a-f]{64}$")
TS = re.compile(r"^(\d{4})-(\d\d)-(\d\d)T(\d\d):(\d\d):(\d\d)Z$")
CASE_ID = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$")
ZERO = "0" * 64
MAX_SAFE = 2 ** 53 - 1


def _no(_):  # integers only: refuse floats and NaN/Infinity
    raise ValueError("floats are not allowed")


def _int(text):  # refuse "-0" and anything beyond +/- (2^53 - 1)
    if text == "-0" or abs(int(text)) > MAX_SAFE:
        raise ValueError("integer not allowed")
    return int(text)


def parse_strict(text):
    return json.loads(text, parse_float=_no, parse_int=_int, parse_constant=_no)


def canon(obj):
    return json.dumps(obj, sort_keys=True, separators=(",", ":"), ensure_ascii=False).encode("utf-8")


def valid_timestamp(ts):
    m = TS.match(ts)
    if not m:
        return False
    year, month, day, hour, minute, second = (int(g) for g in m.groups())
    leap = (year % 4 == 0 and year % 100 != 0) or year % 400 == 0
    days = [31, 29 if leap else 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
    return 1 <= month <= 12 and 1 <= day <= days[month - 1] and hour <= 23 and minute <= 59 and second <= 59


def entry_hash(body):
    return hashlib.sha256(b"nancy:ledger:v1\n" + canon(body)).hexdigest()


def commitment(salt, payload):
    return hashlib.sha256(b"nancy:commit:v1\n" + salt + canon(payload)).hexdigest()


def check(raw):
    """Return (None, n_entries, head) if valid, else (seq, message, None)."""
    lines = raw.split(b"\n")
    if lines.pop() != b"":
        return len(lines), "file must end with exactly one newline", None
    if not lines:
        return 0, "empty ledger: no genesis entry", None
    prev, last_ts, head = ZERO, "", ""
    for i, line in enumerate(lines):
        try:
            e = parse_strict(line.decode("utf-8"))
            if not isinstance(e, dict) or set(e) != KEYS:
                return i, "wrong set of fields", None
            if canon(e) != line:
                return i, "line is not the canonical form of its entry", None
        except ValueError as ex:  # includes bad JSON, bad UTF-8 and lone surrogates
            return i, f"not valid JSON: {ex}", None
        if type(e["v"]) is not int or e["v"] != 1:
            return i, "unsupported version", None
        if type(e["seq"]) is not int or e["seq"] != i:
            return i, "seq not contiguous", None
        if not (isinstance(e["ts"], str) and valid_timestamp(e["ts"])):
            return i, "bad timestamp", None
        if e["ts"] < last_ts:
            return i, "timestamp earlier than the entry before it", None
        if not (isinstance(e["case_id"], str) and CASE_ID.match(e["case_id"])):
            return i, "case_id is not a lowercase UUID version 4", None
        if e["event_type"] not in EVENTS:
            return i, "bad event type", None
        if (e["event_type"] == "ledger_initialised") != (i == 0):
            return i, "ledger_initialised must be the first entry, and only the first", None
        if e["actor_role"] not in ROLES:
            return i, "bad actor role", None
        if not all(isinstance(e[k], str) and HEX64.match(e[k]) for k in ("payload_commitment", "prev_hash", "entry_hash")):
            return i, "hash field is not 64 lowercase hex characters", None
        if i == 0 and e["payload_commitment"] != ZERO:
            return i, "genesis commitment must be all zeros", None
        if e["prev_hash"] != prev:
            return i, "prev_hash does not link to the previous entry", None
        body = {k: v for k, v in e.items() if k != "entry_hash"}
        if entry_hash(body) != e["entry_hash"]:
            return i, "entry_hash does not recompute", None
        prev, last_ts, head = e["entry_hash"], e["ts"], e["entry_hash"]
    return None, len(lines), head


def check_vectors(path):
    """Return a list of failure descriptions (empty = this implementation matches the vectors)."""
    with open(path, encoding="utf-8") as fh:
        vec = json.load(fh)
    bad = []
    for v in vec["canonical"]:
        try:
            got = canon(parse_strict(v["input"])).decode("utf-8")
        except ValueError as ex:
            bad.append(f"canonical {v['name']}: rejected ({ex})")
            continue
        if got != v["expected"]:
            bad.append(f"canonical {v['name']}: got {got!r}")
    for v in vec["rejected"]:
        try:
            parse_strict(v["input"])
        except ValueError:
            continue
        bad.append(f"rejected {v['name']}: was accepted")
    for v in vec["entry_hashes"]:
        if entry_hash(v["body"]) != v["entry_hash"]:
            bad.append(f"entry_hash {v['name']}: mismatch")
    for v in vec["commitments"]:
        if commitment(bytes.fromhex(v["salt_hex"]), v["payload"]) != v["commitment"]:
            bad.append(f"commitment {v['name']}: mismatch")
    return bad


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--vectors":
        problems = check_vectors(sys.argv[2])
        for p in problems:
            print(p)
        print("OK: vectors match" if not problems else f"{len(problems)} vector problem(s)")
        sys.exit(1 if problems else 0)
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    with open(sys.argv[1], "rb") as fh:
        seq, msg, head = check(fh.read())
    if seq is None:
        print(f"OK: {msg} entries, head {head}")
    else:
        print(f"seq {seq}: {msg}")
        sys.exit(1)
