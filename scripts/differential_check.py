#!/usr/bin/env python3
"""Differential check of the two ledger verifiers (Patch 06, add-on B).

Builds a valid synthetic ledger with `nancy`, makes thousands of damaged copies (every single-byte
substitution, each entry deleted, each adjacent pair swapped, each entry duplicated, every
truncation length) and asks both verifiers about each one:

  * `nancy ledger verify`           (Rust, a separate process)
  * `verify_ledger.check()`         (Python, written from ADR-0003, in this process)

Fails if they ever disagree on pass or fail, or if anything passes except an untouched copy or a
cut at an entry boundary (the documented truncation limit). Standard library only.

  python3 scripts/differential_check.py            run from the repository root; uses $NANCY, else target/debug/nancy
"""
import concurrent.futures
import os
import subprocess
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import verify_ledger  # noqa: E402

NANCY = os.environ.get("NANCY", os.path.join("target", "debug", "nancy"))
EVENTS = ["reported", "triaged", "promoted", "request_sent", "response_received"]
SUBSTITUTIONS = (lambda b: b ^ 0x01, lambda b: b ^ 0x20, lambda b: ord("\n"), lambda b: ord(" "), lambda b: 0xFF)


def run(*args):
    return subprocess.run([NANCY, *args], capture_output=True, text=True, check=True).stdout.strip()


def build(directory):
    path = os.path.join(directory, "base.ledger.jsonl")
    run("ledger", "init", path)
    case = run("ledger", "new-case-id")
    for n, event in enumerate(EVENTS):
        run("ledger", "append", path, "--case-id", case, "--event", event, "--role", "system",
            "--commitment", f"{n + 1:064x}")
    with open(path, "rb") as fh:
        return fh.read()


def mutations(raw):
    """Yield (description, bytes, allowed_to_pass)."""
    lines = raw.split(b"\n")[:-1]
    lines = [line + b"\n" for line in lines]
    ends, total = set(), 0
    for line in lines:
        total += len(line)
        ends.add(total)
    yield "unchanged", raw, True
    for i in range(len(raw)):
        for sub in SUBSTITUTIONS:
            new = sub(raw[i])
            if new != raw[i]:
                yield f"byte {i} -> {new:#04x}", raw[:i] + bytes([new]) + raw[i + 1:], False
    for i in range(len(lines) - 1):  # deleting the last entry is a truncation
        yield f"delete entry {i}", b"".join(lines[:i] + lines[i + 1:]), False
    for i in range(len(lines) - 1):
        swapped = lines[:]
        swapped[i], swapped[i + 1] = swapped[i + 1], swapped[i]
        yield f"swap {i},{i + 1}", b"".join(swapped), False
    for i in range(len(lines)):
        yield f"duplicate entry {i}", b"".join(lines[:i + 1] + lines[i:]), False
    for length in range(len(raw)):
        yield f"truncate to {length} bytes", raw[:length], length in ends


def rust_says(directory, name, data):
    path = os.path.join(directory, name)
    with open(path, "wb") as fh:
        fh.write(data)
    done = subprocess.run([NANCY, "ledger", "verify", path], capture_output=True, text=True)
    if done.returncode not in (0, 1):
        raise SystemExit(f"nancy crashed (exit {done.returncode}): {done.stderr}")
    seq = None
    if done.returncode == 1 and done.stderr.startswith("error: seq "):
        seq = int(done.stderr.split()[2].rstrip(":"))
    return done.returncode == 0, seq


def main():
    vector_problems = verify_ledger.check_vectors(os.path.join("tests", "vectors", "ledger-v1.json"))
    if vector_problems:
        raise SystemExit("python verifier fails the shared vectors:\n" + "\n".join(vector_problems))

    with tempfile.TemporaryDirectory() as directory:
        raw = build(directory)
        cases = list(mutations(raw))
        sub_dirs = []
        for n in range(8):
            sub = os.path.join(directory, f"w{n}")
            os.mkdir(sub)
            sub_dirs.append(sub)

        def one(index):
            description, data, allowed = cases[index]
            rust_ok, rust_seq = rust_says(sub_dirs[index % len(sub_dirs)], "m.jsonl", data)
            py_seq, _, _ = verify_ledger.check(data)
            return description, allowed, rust_ok, rust_seq, py_seq is None, py_seq

        failures, seq_differs = [], 0
        # Batches of 8: within a batch, task k uses worker directory k, so no two tasks share a file.
        for start in range(0, len(cases), 8):
            batch = range(start, min(start + 8, len(cases)))
            with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
                results = list(pool.map(one, batch))
            for description, allowed, rust_ok, rust_seq, py_ok, py_seq in results:
                if rust_ok != py_ok:
                    failures.append(f"DISAGREE on {description}: rust={'pass' if rust_ok else 'fail'} "
                                    f"python={'pass' if py_ok else 'fail'}")
                elif rust_ok and not allowed:
                    failures.append(f"UNDETECTED: {description}")
                elif not rust_ok and allowed:
                    failures.append(f"FALSE ALARM: {description}")
                elif not rust_ok and rust_seq != py_seq:
                    seq_differs += 1

    print(f"{len(cases)} damaged copies checked; verifiers disagreed on pass/fail {sum(f.startswith('DISAGREE') for f in failures)} times; "
          f"first-error seq differed on {seq_differs} (informational)")
    for line in failures[:20]:
        print(line)
    if failures:
        raise SystemExit(1)
    print("OK: both verifiers agree on every copy; only tail truncation at an entry boundary passes")


if __name__ == "__main__":
    main()
