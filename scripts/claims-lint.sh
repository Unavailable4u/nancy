#!/usr/bin/env bash
# Red line 14: fail on words that promise more than the design supports.
# Skipped: files that explain the rule and research notes that quote other people's claims.
# A line that must quote a banned phrase carries `claims-lint: ok`.
set -euo pipefail
export LC_ALL=C.UTF-8
pattern='immutable|tamper[- ]proof|unhackable|100% secure|military[- ]grade|verified deletion|legally deleted|inmutable|eliminación verificada|borrado verificado'
hits=$(grep -rniE "$pattern" README.md docs taxonomy regime 2>/dev/null \
  | grep -v -e '^docs/security/red-lines\.md:' -e '^docs/patches/' -e '^docs/research/' \
  | grep -v -e 'claims-lint: ok' \
  | grep -viE '(not|never|isn.t) +(\*\*)?tamper[- ]proof' || true)
if [ -n "$hits" ]; then
  echo "Over-strong claims (say: tamper-evident, attested, challenged):"; echo "$hits"; exit 1
fi
echo "ok: no over-strong claims"
