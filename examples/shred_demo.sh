#!/usr/bin/env bash
# Synthetic demo of crypto-shredding: five records, shred the third, show the ledger still
# verifies, reading the third fails with "shredded", and the other four still decrypt.
#
#   bash examples/shred_demo.sh                  uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/shred_demo.sh
#
# Everything is synthetic and lives in a temporary directory that is deleted on exit, KEK
# included. Nothing is written to the repository, so there is no demo keystore to commit. The
# script exits non-zero if anything does something unexpected, above all if a read after
# shredding still succeeds, and its last line is "PASS: ..." when every step behaved as
# documented.
#
# This is crypto-shredding, not legal deletion (open question 7). See
# docs/security/shredding-limits.md.
set -euo pipefail

NANCY=${NANCY:-nancy}
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ledger="$tmp/demo.ledger.jsonl"
kek_dir="$tmp/kek-custody"        # the KEK lives apart from the stores it protects
keystore="$tmp/keystore"
payloads="$tmp/payloads"
kek="$kek_dir/demo.kek"

say() { printf '\n== %s\n' "$*"; }
nancy() { $NANCY "$@"; }
stores=(--keystore "$keystore" --payloads "$payloads" --kek "$kek")

say "1. Set up: ledger, KEK, key store and payload store"
mkdir -m 700 "$kek_dir"
nancy ledger init "$ledger"
nancy shred init "${stores[@]}" >/dev/null
echo "key store, payload store and KEK created; the KEK is in its own directory"
case_id=$(nancy ledger new-case-id)

say "2. Add five synthetic records"
records=()
n=0
for event in promoted order_issued attestation_received challenge_run response_received; do
  n=$((n + 1))
  printf '{"synthetic":true,"record":%d,"kind":"%s"}' "$n" "$event" > "$tmp/payload.json"
  added=$(nancy shred add "$ledger" "${stores[@]}" --case-id "$case_id" --event "$event" \
    --role custodian --payload-file "$tmp/payload.json")
  records+=("$(printf '%s\n' "$added" | sed -n 's/^record id: //p')")
  echo "record $n -> ${records[$((n - 1))]}"
done
third=${records[2]}

say "3. The ledger verifies, and every record decrypts and matches its commitment"
nancy ledger verify "$ledger"
for i in 0 1 2 3 4; do nancy shred check "$ledger" "${stores[@]}" --record-id "${records[$i]}" >/dev/null; done
echo "all five records decrypt and match"

say "4. Shred record 3"
nancy shred record "$ledger" "${stores[@]}" --record-id "$third" --role custodian

say "5. The ledger still verifies"
nancy ledger verify "$ledger"

say "6. Reading record 3 now fails with 'shredded'"
if reply=$(nancy shred check "$ledger" "${stores[@]}" --record-id "$third" 2>&1); then
  echo "FAIL: a shredded record could still be read"; exit 1
fi
echo "$reply"
case "$reply" in *"was shredded"*) ;; *) echo "FAIL: the error did not say shredded"; exit 1 ;; esac

say "7. The other four still decrypt"
for i in 0 1 3 4; do
  nancy shred check "$ledger" "${stores[@]}" --record-id "${records[$i]}"
done

say "8. Shredding again changes nothing"
before=$(cat "$ledger")
again=$(nancy shred record "$ledger" "${stores[@]}" --record-id "$third")
echo "$again" | head -n 1
case "$again" in *"nothing changed"*) ;; *) echo "FAIL: a repeated shred did not say so"; exit 1 ;; esac
[ "$before" = "$(cat "$ledger")" ] || { echo "FAIL: a repeated shred changed the ledger"; exit 1; }

say "9. No record content is in the ledger"
if grep -q 'synthetic' "$ledger"; then echo "FAIL: payload content found in the ledger"; exit 1; fi
echo "the ledger holds commitments only"

echo
echo "PASS: five records added; record 3 shredded; the ledger still verifies; record 3 cannot be read; the other four decrypt; a repeat shred changed nothing (crypto-shredding, not legal deletion)"
