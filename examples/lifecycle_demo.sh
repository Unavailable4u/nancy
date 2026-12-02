#!/usr/bin/env bash
# Synthetic demo of the case lifecycle (Patch 12): four cases are walked through their steps, an
# illegal step is refused and writes nothing, and the ledger is compared with a status export,
# first matching, then after a status was changed in the intake tool without being recorded.
#
#   bash examples/lifecycle_demo.sh                  uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/lifecycle_demo.sh
#
# Everything is synthetic and lives in a temporary directory that is deleted on exit, KEK
# included. The script exits non-zero if anything does something unexpected, and its last line
# is "PASS: ..." when every step behaved as documented. Run it from the repository root, or any
# directory: it finds deploy/globaleaks/ from its own location.
set -euo pipefail

NANCY=${NANCY:-nancy}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
deploy="$here/../deploy/globaleaks"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ledger="$tmp/demo.ledger.jsonl"
kek_dir="$tmp/kek-custody"
keystore="$tmp/keystore"
payloads="$tmp/payloads"
kek="$kek_dir/demo.kek"
stores=(--keystore "$keystore" --payloads "$payloads" --kek "$kek")

say() { printf '\n== %s\n' "$*"; }
promote() { # promote CASE: `promoted` goes through the promotion gate (Patch 13); a plain step is refused
  nancy promote add "$ledger" "${stores[@]}" --taxonomy "$here/../taxonomy/v0" \
    --case-id "$1" --role recipient --form - >/dev/null <<'JSON'
{"occurred_period": "2026-03", "affected_group": ["adult_consumer"], "consent_quality": [],
 "context": ["consumer_recreational"], "data_layer": [], "harm_status": [], "harm_type": ["surveillance"],
 "permanence": [], "regime": [], "remedy_status": [], "right_affected": [],
 "checklist": {"public_matter": "no", "small_employer": "no", "unique_public_timing": "no"},
 "decision": {"overrides": ["rare_combination"], "second_approval": {"role": "custodian"}}}
JSON
}
nancy() { $NANCY "$@"; }
step() { # step CASE EVENT: record one lifecycle step, quietly
  nancy lifecycle transition "$ledger" "${stores[@]}" --case-id "$1" --event "$2" --role custodian >/dev/null
}

say "1. Set up: ledger, KEK, key store and payload store"
mkdir -m 700 "$kek_dir"
nancy ledger init "$ledger"
nancy shred init "${stores[@]}" >/dev/null
echo "created; the KEK is in its own directory"

say "2. The status configuration has everything the lifecycle needs"
nancy lifecycle check-config "$deploy/statuses.json"

say "3. Walk four cases through their steps"
a=$(nancy ledger new-case-id); b=$(nancy ledger new-case-id)
c=$(nancy ledger new-case-id); d=$(nancy ledger new-case-id)
for case in "$a" "$b" "$c" "$d"; do step "$case" reported; done
for case in "$b" "$c" "$d"; do step "$case" triaged; done
promote "$b"                                          # not shown in the intake tool, on purpose
for case in "$c" "$d"; do step "$case" legal_route_chosen; step "$case" request_sent; done
step "$c" attestation_received                       # external: only the ledger can show these
step "$c" challenge_run
step "$d" closed
nancy lifecycle status "$ledger"

say "4. An illegal step is refused and writes nothing"
before=$(cat "$ledger")
if reply=$(nancy lifecycle transition "$ledger" "${stores[@]}" --case-id "$a" --event order_issued \
    --role custodian 2>&1); then
  echo "FAIL: reported -> order_issued was accepted"; exit 1
fi
echo "$reply"
case "$reply" in *"cannot move to"*) ;; *) echo "FAIL: the refusal did not say why"; exit 1 ;; esac
[ "$before" = "$(cat "$ledger")" ] || { echo "FAIL: a refused step changed the ledger"; exit 1; }
echo "the ledger is byte-for-byte unchanged"

say "5. Nothing follows a closed case"
if nancy lifecycle transition "$ledger" "${stores[@]}" --case-id "$d" --event request_sent \
    --role custodian >/dev/null 2>&1; then
  echo "FAIL: a step after closed was accepted"; exit 1
fi
echo "refused"

say "6. The ledger still verifies"
nancy ledger verify "$ledger"

say "7. Drift report against the synthetic status export: the counts agree"
nancy lifecycle drift "$ledger" --export "$deploy/synthetic-status-export.json"

say "8. Someone moves a report to 'Triaged' in the intake tool and does not record it"
# Same export, with one report moved from Reported to Triaged. No tool wrote that to the ledger.
drifted="$tmp/drifted-export.json"
sed -e '0,/"reports": 1/s//"reports": 0/' \
    -e '0,/"status": "6f1d6a5e-0c1b-4f0e-9a52-2d1c7b8e0002", "reports": 1/s//"status": "6f1d6a5e-0c1b-4f0e-9a52-2d1c7b8e0002", "reports": 2/' \
    "$deploy/synthetic-status-export.json" > "$drifted"
if reply=$(nancy lifecycle drift "$ledger" --export "$drifted"); then
  echo "$reply"; echo "FAIL: drift was not reported"; exit 1
fi
echo "$reply"
case "$reply" in *"Result: DRIFT"*) ;; *) echo "FAIL: the report did not say DRIFT"; exit 1 ;; esac

say "9. A step written with the low-level tool is caught when states are read back"
# `nancy ledger append` is the low-level tool: it checks the ledger's format, not the lifecycle.
# Case b is `promoted`; an order cannot come straight after that.
nancy ledger append "$ledger" --case-id "$b" --event order_issued --role custodian \
  --commitment 0000000000000000000000000000000000000000000000000000000000000000 >/dev/null
nancy ledger verify "$ledger" >/dev/null
echo "the ledger still verifies: its format is fine"
if nancy lifecycle status "$ledger" >"$tmp/status.out" 2>"$tmp/status.err"; then
  echo "FAIL: an illegal entry was not flagged"; exit 1
fi
cat "$tmp/status.err"
if nancy lifecycle drift "$ledger" --export "$deploy/synthetic-status-export.json" >"$tmp/drift.out"; then
  echo "FAIL: the drift report did not flag the illegal entry"; exit 1
fi
grep -q "break the lifecycle" "$tmp/drift.out" || { echo "FAIL: the drift report did not name it"; exit 1; }
echo "the drift report flags it too, even though every count still agrees"

echo
echo "PASS: illegal steps refused, drift detected, entries that skip the state machine caught"
