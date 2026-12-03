#!/usr/bin/env bash
# Synthetic demo of the promotion gate (Patch 13): a form with no free text, a risk checklist, a
# blocked record that cannot be promoted without a logged override and a second approver, a
# refusal that writes nothing, and an audit that finds a promotion written around the gate.
#
#   bash examples/promotion_demo.sh                  uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/promotion_demo.sh
#
# Everything is synthetic and lives in a temporary directory that is deleted on exit, KEK
# included. Forms are piped in on standard input and never written to a file. The script exits
# non-zero if anything does something unexpected, and its last line is "PASS: ..." when every step
# behaved as documented. It finds taxonomy/v0 from its own location.
set -euo pipefail

NANCY=${NANCY:-nancy}
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
taxonomy="$here/../taxonomy/v0"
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
step() { nancy lifecycle transition "$ledger" "${stores[@]}" --case-id "$1" --event "$2" --role custodian >/dev/null; }
triaged_case() { local c; c=$(nancy ledger new-case-id); step "$c" reported; step "$c" triaged; echo "$c"; }
# gate COMMAND CASE ROLE FORM: pipe a form to `nancy promote COMMAND`; the form is never a file.
gate() { printf '%s' "$4" | nancy promote "$1" "$ledger" "${stores[@]}" --taxonomy "$taxonomy" \
  --case-id "$2" --role "$3" --form -; }
fail() { echo "FAIL: $*"; exit 1; }

# The form's record part: taxonomy values and a period, nothing else.
record='"occurred_period": "2026-03", "affected_group": ["adult_consumer"], "consent_quality": ["bundled_in_terms"],
 "context": ["consumer_recreational"], "data_layer": ["derived_metric"], "harm_status": ["realized"],
 "harm_type": ["surveillance"], "permanence": ["functional"], "regime": ["law_19628"],
 "remedy_status": ["none_sought"], "right_affected": ["mental_privacy"]'
clean='"checklist": {"public_matter": "no", "small_employer": "no", "unique_public_timing": "no"}'
form_plain="{$record, $clean}"
form_override="{$record, $clean, \"decision\": {\"overrides\": [\"rare_combination\"], \"second_approval\": {\"role\": \"custodian\"}}}"

say "1. Set up: ledger, KEK, key store and payload store"
mkdir -m 700 "$kek_dir"
nancy ledger init "$ledger"
nancy shred init "${stores[@]}" >/dev/null
echo "created; the KEK is in its own directory"

say "2. The form has no field for text; a blank template is refused, not read as \"no\""
# Read the whole output first: `grep -q` exits at the first match, and under `pipefail` the early
# exit can make `nancy` die of a broken pipe and the check fail now and then.
template=$(nancy promote template --taxonomy "$taxonomy" 2>/dev/null)
grep -q '"occurred_period": null' <<<"$template" || fail "the template does not start blank"
a=$(triaged_case)
if blank=$(nancy promote template --taxonomy "$taxonomy" 2>/dev/null | nancy promote check "$ledger" "${stores[@]}" \
    --taxonomy "$taxonomy" --case-id "$a" --form - 2>&1); then fail "a blank form was accepted"; fi
case "$blank" in *"is not valid"*) echo "refused: the blank form is not valid" ;; *) fail "wrong refusal: $blank" ;; esac
if reply=$(gate check "$a" recipient '{"occurred_period": "2026-03-04", "notes": "free text"}' 2>&1); then
  fail "a form with a day and a free-text field was accepted"; fi
case "$reply" in *"free text"*) fail "the refusal echoed what was typed" ;; esac
echo "refused: a day, and a field the form does not have; the message does not repeat what was typed"

say "3. Dry run: a clean-looking record is still blocked, because few records exist (SC-3)"
before=$(cat "$ledger")
if reply=$(gate check "$a" recipient "$form_plain" 2>&1); then fail "a rare record was accepted without a decision"; fi
echo "$reply" | sed 's/^/   /'
case "$reply" in *"rare_combination"*"BLOCKED"* | *"BLOCKED"*"rare_combination"*) ;; *) fail "the rare combination was not blocked" ;; esac
[ "$before" = "$(cat "$ledger")" ] || fail "a dry run changed the ledger"
echo "the ledger is byte-for-byte unchanged"

say "4. A plain lifecycle step cannot promote"
if reply=$(nancy lifecycle transition "$ledger" "${stores[@]}" --case-id "$a" --event promoted --role custodian 2>&1); then
  fail "a plain transition promoted a case"; fi
case "$reply" in *"promotion gate"*) echo "refused: it goes through the promotion gate" ;; *) fail "wrong refusal: $reply" ;; esac
[ "$before" = "$(cat "$ledger")" ] || fail "a refused step changed the ledger"

say "5. Promote with a logged override and a second approver"
if gate add "$a" recipient "$form_plain" >/dev/null 2>&1; then fail "promoted without an override"; fi
if gate add "$a" system "$form_override" >/dev/null 2>&1; then fail "system promoted a record"; fi
same='"decision": {"overrides": ["rare_combination"], "second_approval": {"role": "recipient"}}'
if gate add "$a" recipient "{$record, $clean, $same}" >/dev/null 2>&1; then fail "self-approval was accepted"; fi
[ "$before" = "$(cat "$ledger")" ] || fail "a refused promotion changed the ledger"
gate add "$a" recipient "$form_override" | tail -n 6
nancy ledger verify "$ledger"

say "6. The record is encrypted: no taxonomy value appears in any file"
if grep -rIl -e surveillance -e mental_privacy -e bundled_in_terms "$ledger" "$keystore" "$payloads" "$kek_dir" >/dev/null 2>&1; then
  fail "a record value is readable on disk"; fi
echo "the ledger, key store, payload store and KEK hold none of the record's values"

say "7. A risky record: a minor, and a matter that may go public"
risky_record="${record/\[\"adult_consumer\"\]/[\"minor\"]}"
risky_checks='"checklist": {"public_matter": "yes", "small_employer": "no", "unique_public_timing": "no"}'
b=$(triaged_case)
before=$(cat "$ledger")
if reply=$(gate check "$b" recipient "{$risky_record, $risky_checks}" 2>&1); then fail "a risky record was accepted"; fi
echo "$reply" | grep -E "BLOCKED|FLAGGED" | sed 's/^/   /'
for flag in public_matter minor; do case "$reply" in *"$flag"*) ;; *) fail "$flag was not flagged" ;; esac; done
exception='"decision": {"acknowledged": ["minor"], "overrides": ["public_matter", "rare_combination"], "second_approval": {"exception": "no_second_person_available"}}'
if gate add "$b" recipient "{$risky_record, $risky_checks, $exception}" >/dev/null 2>&1; then
  fail "a minor and a public matter went ahead with no second person"; fi
[ "$before" = "$(cat "$ledger")" ] || fail "a refused promotion changed the ledger"
echo "refused without a second approver; nothing was written"
full='"decision": {"acknowledged": ["minor"], "overrides": ["public_matter", "rare_combination"], "second_approval": {"role": "lawyer"}}'
gate add "$b" recipient "{$risky_record, $risky_checks, $full}" >/dev/null
echo "promoted with every flag confirmed or overridden, and a second approver"

say "8. Audit: both promotions are backed, and the overrides are listed for the release review"
nancy promote audit "$ledger" "${stores[@]}" --taxonomy "$taxonomy"

say "9. A promotion written around the gate is found"
c=$(triaged_case)
nancy ledger append "$ledger" --case-id "$c" --event promoted --role custodian \
  --commitment 0000000000000000000000000000000000000000000000000000000000000000 >/dev/null
nancy ledger verify "$ledger" >/dev/null
echo "the ledger still verifies: its format is fine"
if reply=$(nancy promote audit "$ledger" "${stores[@]}" --taxonomy "$taxonomy" 2>&1); then
  fail "the audit passed a promotion with no record behind it"; fi
echo "$reply" | tail -n 2 | sed 's/^/   /'
case "$reply" in *"not backed by a readable record"*) ;; *) fail "the audit did not name the problem" ;; esac

echo
echo "PASS: blank forms and free text refused, risky records blocked without an override and a second approver, refusals write nothing, a promotion around the gate is found"
