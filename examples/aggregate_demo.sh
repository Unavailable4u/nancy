#!/usr/bin/env bash
# Synthetic demo of aggregates (Patch 18): a small dataset publishes nothing, a larger one
# publishes counts with every cell below k hidden, a second run gives the same bytes, a second
# release that would undo the first is refused, and the report is a marked draft.
#
#   bash examples/aggregate_demo.sh                  uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/aggregate_demo.sh
#
# Everything is synthetic and lives in a temporary directory that is deleted on exit, KEK
# included. The script exits non-zero if anything does something unexpected, and its last line is
# "PASS: ..." when every step behaved as documented. It finds taxonomy/v0, regime/ and
# cases/public from its own location. The k in use is the placeholder; nothing here is a number
# anyone may quote.
set -euo pipefail

NANCY=${NANCY:-nancy}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
taxonomy="$root/taxonomy/v0"
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ledger="$tmp/demo.ledger.jsonl"
kek_dir="$tmp/kek-custody"
keystore="$tmp/keystore"
payloads="$tmp/payloads"
kek="$kek_dir/demo.kek"
stores=(--keystore "$keystore" --payloads "$payloads" --kek "$kek")

say() { printf '\n== %s\n' "$*"; }
nancy() { $NANCY "$@"; }
fail() { echo "FAIL: $*"; exit 1; }

# promote_one HARM CONTEXT GROUP: one synthetic record through the gate. The gate wants a second
# approver every time, an override while the combination is rare and an acknowledgement for a
# minor, so try the decisions in turn; the first that the gate accepts is used.
promote_one() {
  local case record decision
  case=$(nancy ledger new-case-id)
  for event in reported triaged; do
    nancy lifecycle transition "$ledger" "${stores[@]}" --case-id "$case" --event "$event" --role custodian >/dev/null
  done
  record="\"occurred_period\": \"2026-03\", \"affected_group\": [\"$3\"], \"consent_quality\": [\"bundled_in_terms\"],
    \"context\": [\"$2\"], \"data_layer\": [\"derived_metric\"], \"harm_status\": [\"realized\"], \"harm_type\": [\"$1\"],
    \"permanence\": [\"functional\"], \"regime\": [\"law_19628\"], \"remedy_status\": [\"none_sought\"],
    \"right_affected\": [\"mental_privacy\"],
    \"checklist\": {\"public_matter\": \"no\", \"small_employer\": \"no\", \"unique_public_timing\": \"no\"}"
  for decision in \
    '' \
    '"overrides": ["rare_combination"],' \
    '"acknowledged": ["minor"],' \
    '"acknowledged": ["minor"], "overrides": ["rare_combination"],'; do
    if printf '{%s, "decision": {%s "second_approval": {"role": "custodian"}}}' "$record" "$decision" |
      nancy promote add "$ledger" "${stores[@]}" --taxonomy "$taxonomy" --case-id "$case" --role recipient --form - >/dev/null 2>&1; then
      return 0
    fi
  done
  fail "a synthetic record could not be promoted"
}

# seed N: add N records in a fixed mix, continuing from the number already added.
added=0
seed() {
  local i
  for ((i = 0; i < $1; i++)); do
    case $(((added + i) % 4)) in
      0 | 1) promote_one surveillance workplace worker ;;
      2) promote_one commercialization research adult_consumer ;;
      *) promote_one breach_or_hacking education minor ;;
    esac
  done
  added=$((added + $1))
}

# no_cell_below K FILE: every published count is at least K.
no_cell_below() {
  awk -v k="$1" '/"count":/ { v = $2; gsub(/[^0-9]/, "", v); if (v != "" && v + 0 < k) bad = 1 } END { exit bad }' "$2"
}

build() { nancy aggregate build "$ledger" "${stores[@]}" --taxonomy "$taxonomy" "$@"; }

say "1. Set up: ledger, KEK, key store and payload store"
mkdir -m 700 "$kek_dir"
nancy ledger init "$ledger"
nancy shred init "${stores[@]}" >/dev/null
echo "created; the KEK is in its own directory"

say "2. A small dataset: 6 records, so nothing is published, not even the total"
seed 6
build --out "$tmp/small.json" | sed 's/^/   /'
grep -q '"records": null' "$tmp/small.json" || fail "the total of a small dataset was published"
if grep -E '"count": [0-9]' "$tmp/small.json" >/dev/null; then fail "a small dataset published a count"; fi
echo "no count and no total: with few records every cell is small"

say "3. A larger dataset: 60 records. Counts appear, none below k, no percentage"
seed 54
build --out "$tmp/release-1.json" | sed 's/^/   /'
grep -q '"records": 60' "$tmp/release-1.json" || fail "the total was not published"
k=$(sed -n 's/.*"k": \([0-9]*\),.*/\1/p' "$tmp/release-1.json")
[ "$k" -ge 2 ] || fail "k was not read from the release"
no_cell_below "$k" "$tmp/release-1.json" || fail "a published cell is below k = $k"
grep -qE '"count": [0-9]' "$tmp/release-1.json" || fail "60 records published nothing"
if grep -qE '%|percent' "$tmp/release-1.json"; then fail "the release holds a percentage"; fi
grep -q '"publishable": false' "$tmp/release-1.json" || fail "the release is not marked as a draft"
echo "every published count is at least $k; the release is marked as a draft"

say "4. A second run gives the same bytes"
build --out "$tmp/release-1b.json" >/dev/null
cmp "$tmp/release-1.json" "$tmp/release-1b.json" || fail "two runs on the same data differ"
echo "byte-identical"

say "5. Three more records: a release that would show how few changed is refused"
seed 3
if reply=$(build --out "$tmp/release-2.json" --previous "$tmp/release-1.json" 2>&1); then
  fail "a release 3 records after the first was accepted"; fi
echo "$reply" | grep -E "^refused|^error" | head -n 4 | sed 's/^/   /'
[ ! -e "$tmp/release-2.json" ] || fail "a refused release wrote a file"
echo "nothing was written"

say "6. The check on two releases: the same release passes; much more data may still be refused"
nancy aggregate check "$tmp/release-1.json" "$tmp/release-1b.json"
seed 57
if build --out "$tmp/release-3.json" --previous "$tmp/release-1.json" > "$tmp/grown.log" 2>&1; then
  nancy aggregate check "$tmp/release-1.json" "$tmp/release-3.json"
  echo "120 records: the new release passes the check against the first"
else
  [ ! -e "$tmp/release-3.json" ] || fail "a refused release wrote a file"
  grep -E "^refused" "$tmp/grown.log" | head -n 3 | sed 's/^/   /'
  echo "120 records: refused, because the first release hid cells the new data would show; nothing was written."
  echo "A series needs a decision by a person (ADR-0014): the check only ever refuses, it never publishes more."
fi

say "7. The report: both languages, a draft, no gap listed while no lawyer has reviewed a row"
nancy aggregate report "$tmp/release-1.json" --taxonomy "$taxonomy" --regime "$root/regime" \
  --cases "$root/cases/public" --out "$tmp/report" | sed 's/^/   /'
en="$tmp/report/report.draft.en.md"
es="$tmp/report/report.draft.es.md"
grep -q 'DRAFT. NOT FOR PUBLICATION.' "$en" || fail "the English report is not marked as a draft"
grep -q 'BORRADOR. NO PUBLICAR.' "$es" || fail "the Spanish report is not marked as a draft"
grep -q 'No row of the Chile regime map has been reviewed' "$en" || fail "the report does not say that no regime row is reviewed"
grep -q 'emotiv-insight-neural-data' "$en" || fail "the appendix does not list the public cases"
if grep -q '%' "$en" "$es"; then fail "the report holds a percentage"; fi

echo
echo "PASS: nothing published for a small dataset, no published cell below k, a second run is byte-identical, a release that would undo an earlier one is refused, the report is a marked draft"
