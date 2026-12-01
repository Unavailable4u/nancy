#!/usr/bin/env bash
# Synthetic demo of the Nancy ledger: build one, verify it, tamper with it, watch verification fail.
#
#   bash examples/ledger_demo.sh                 uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/ledger_demo.sh
#
# Everything is synthetic and lives in a temporary directory that is deleted on exit. Nothing is
# written to the repository. The script exits non-zero if anything does something unexpected, and
# its last line is "PASS: ..." when every step behaved as documented.
set -euo pipefail

NANCY=${NANCY:-nancy}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ledger="$tmp/demo.ledger.jsonl"

say() { printf '\n== %s\n' "$*"; }
nancy() { $NANCY "$@"; }
sha256() { if command -v sha256sum >/dev/null; then sha256sum; else shasum -a 256; fi | cut -d' ' -f1; }
# Stand-in commitments made from made-up strings. Real commitments are salted (ADR-0003); a demo
# has no secrets to protect, so it skips the salt and says so.
commitment() { printf 'synthetic demo payload: %s' "$1" | sha256; }
head_hash() { nancy ledger head "$1" | sed -n 's/^entry_hash: //p'; }

say "1. Create a ledger and record a made-up case"
nancy ledger init "$ledger"
case_id=$(nancy ledger new-case-id)
for step in "reported:recipient" "triaged:custodian" "promoted:custodian" "request_sent:lawyer" "response_received:lawyer"; do
  event=${step%%:*}; role=${step##*:}
  nancy ledger append "$ledger" --case-id "$case_id" --event "$event" --role "$role" \
    --commitment "$(commitment "$event")" >/dev/null
done

say "2. Verify it"
nancy ledger verify "$ledger"

say "3. Anchor the head (in real use: publish it, or timestamp it, somewhere else)"
anchored=$(head_hash "$ledger")
echo "anchored head: $anchored"

say "4. Tamper: change one entry's event type"
sed 's/"event_type":"triaged"/"event_type":"promoted"/' "$ledger" > "$tmp/changed.jsonl"
if nancy ledger verify "$tmp/changed.jsonl"; then echo "FAIL: a changed entry was not detected"; exit 1; fi

say "5. Tamper: delete a middle entry"
sed '3d' "$ledger" > "$tmp/deleted.jsonl"
if nancy ledger verify "$tmp/deleted.jsonl"; then echo "FAIL: a deleted entry was not detected"; exit 1; fi

say "6. Tamper: swap two entries"
{ sed -n '1,2p' "$ledger"; sed -n '4p' "$ledger"; sed -n '3p' "$ledger"; sed -n '5,$p' "$ledger"; } > "$tmp/swapped.jsonl"
if nancy ledger verify "$tmp/swapped.jsonl"; then echo "FAIL: reordered entries were not detected"; exit 1; fi

say "7. The limit: cut entries off the end"
head -n 4 "$ledger" > "$tmp/truncated.jsonl"
nancy ledger verify "$tmp/truncated.jsonl"   # passes, on purpose: see docs/security/ledger-guarantees.md
if [ "$(head_hash "$tmp/truncated.jsonl")" = "$anchored" ]; then
  echo "FAIL: the truncated ledger has the anchored head"; exit 1
fi
echo "Verification passed, but the head is not the anchored one: that is how truncation is caught."

say "8. The original is untouched and still verifies"
nancy ledger verify "$ledger" >/dev/null
[ "$(head_hash "$ledger")" = "$anchored" ] || { echo "FAIL: the original changed"; exit 1; }

echo
echo "PASS: ledger built and verified; a changed, a deleted and a reordered entry were each detected; truncation passed verify and was caught only by the anchored head"
