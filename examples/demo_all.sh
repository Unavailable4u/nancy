#!/usr/bin/env bash
# One-command demo (Patch 10): runs every synthetic check and demo, prints one line per step and
# a final PASS line. Exits non-zero at the first step that does not behave as documented.
#
#   make demo                                          builds, then runs this script
#   bash examples/demo_all.sh                          uses `nancy` from PATH
#   NANCY=./target/debug/nancy bash examples/demo_all.sh
#   NANCY="cargo run --quiet --" bash examples/demo_all.sh
#
# Steps: taxonomy validation, case validation and summary, taxonomy build (twice, compared),
# ledger demo with tamper detection, shred demo, deletion-evidence examples, lifecycle demo,
# promotion demo, receipt and anchor demo, Chile regime map (validate, published and draft build),
# aggregates (suppression, differencing check, report).
#
# Settings (environment):
#   NANCY_DEMO_VERBOSE=1       show the full output of every step
#   NANCY_DEMO_BUDGET_SECS=N   fail if the script itself takes longer than N seconds (default 120;
#                              building the binary is not counted: see docs/loi/evidence.md)
#   NANCY_DEMO_STRICT=1        fail instead of skipping a step whose feature is not merged yet.
#                              Use it for the run you quote and for the `loi-2026-12` tag.
#
# Everything is synthetic or a public record with a cited source. Scratch files go to a temporary
# directory that is deleted on exit; nothing is written to the repository.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)

NANCY=${NANCY:-nancy}
# A relative path to the binary must still work after the `cd` below.
if [[ $NANCY != *" "* && $NANCY == */* && $NANCY != /* ]]; then
  NANCY="$PWD/${NANCY#./}"
fi
export NANCY
cd "$root"   # the commands below read taxonomy/v0 and cases/public relative to the repository root

VERBOSE=${NANCY_DEMO_VERBOSE:-0}
BUDGET=${NANCY_DEMO_BUDGET_SECS:-120}
STRICT=${NANCY_DEMO_STRICT:-0}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
log="$tmp/step.log"

# Deletion-evidence examples (Patch 08). File names follow the Patch 08 guide; change them here if
# the patch used others.
deletion_dir=examples/deletion
del_order=$deletion_dir/order.json
del_complete=$deletion_dir/attestation.complete.json
del_incomplete=$deletion_dir/attestation.incomplete.json
del_forged=$deletion_dir/attestation.forged.json

total=12
step=0
skipped=0
label=""

begin() { step=$((step + 1)); label=$1; : > "$log"; }

show_log() {
  if [ "$VERBOSE" = 1 ]; then sed 's/^/        | /' "$log"; fi
}

pass() {
  printf '[%d/%d] %-20s PASS     %s\n' "$step" "$total" "$label" "$1"
  show_log
}

skip() {
  skipped=$((skipped + 1))
  printf '[%d/%d] %-20s SKIPPED  %s\n' "$step" "$total" "$label" "$1"
}

fail() {
  printf '[%d/%d] %-20s FAIL     %s\n' "$step" "$total" "$label" "$1" >&2
  if [ -s "$log" ]; then echo "--- output of this step ---" >&2; cat "$log" >&2; fi
  exit 1
}

# Pull one fact out of a step's output. If the wording of a command changes, the line is just
# shorter; the step still passes or fails on the command's exit code, not on this text.
line() { sed -n "${1}p" "$log"; }

printf 'Nancy demo: synthetic data and public records only; nothing is written to the repository.\n\n'

# 1. Taxonomy validation
begin "taxonomy validate"
$NANCY taxonomy validate > "$log" 2>&1 || fail "the taxonomy does not validate"
pass "$(line 1 | sed 's/^taxonomy [^ ]* at [^:]*: //'); $(line 2 | sed 's/;.*//')"

# 2. Case validation
begin "cases validate"
$NANCY cases validate > "$log" 2>&1 || fail "a public case does not validate"
pass "$(line 1 | sed 's/ at [^:]*:/:/'); $(grep -c '^note:' "$log" || true) notes"

# 3. Case summary
begin "cases summary"
$NANCY cases summary > "$log" 2>&1 || fail "the case summary failed"
pass "$(grep -m1 -E '^[0-9]+ cases \(' "$log" || line 1)"

# 4. Taxonomy build, twice, into scratch directories: the same taxonomy must give the same bytes.
begin "taxonomy build"
{
  $NANCY taxonomy build --out "$tmp/build-a" &&
    $NANCY taxonomy build --out "$tmp/build-b" &&
    diff -r "$tmp/build-a" "$tmp/build-b"
} > "$log" 2>&1 || fail "the build failed, or two builds differ"
pass "$(find "$tmp/build-a" -type f | wc -l | tr -d ' ') files; a second build is byte-identical"

# 5. Ledger demo: build, verify, tamper three ways, show the truncation limit.
begin "ledger demo"
bash "$here/ledger_demo.sh" > "$log" 2>&1 || fail "the ledger demo failed"
case "$(tail -n 1 "$log")" in PASS:*) ;; *) fail "the ledger demo did not end with a PASS line" ;; esac
pass "changed, deleted and reordered entries detected; truncation needs the anchored head"

# 6. Shred demo.
begin "shred demo"
bash "$here/shred_demo.sh" > "$log" 2>&1 || fail "the shred demo failed"
case "$(tail -n 1 "$log")" in PASS:*) ;; *) fail "the shred demo did not end with a PASS line" ;; esac
pass "shredded record unreadable, ledger still verifies (not legal deletion)"

# 7. Deletion-evidence examples: the complete ones must be accepted, the incomplete and the forged
#    ones must be rejected. Needs Patch 08.
begin "deletion evidence"
if ! $NANCY deletion --help > /dev/null 2>&1; then
  if [ "$STRICT" = 1 ]; then fail "'nancy deletion' does not exist (Patch 08 is not merged) and NANCY_DEMO_STRICT=1"; fi
  skip "'nancy deletion' not found (Patch 08 not merged)"
else
  for f in "$del_order" "$del_complete" "$del_incomplete" "$del_forged"; do
    [ -f "$f" ] || fail "missing example $f (see the file names at the top of this script)"
  done
  { $NANCY deletion validate-order "$del_order" &&
      $NANCY deletion validate-attestation "$del_complete" &&
      $NANCY deletion verify "$del_complete"; } > "$log" 2>&1 \
    || fail "the complete order or attestation was rejected"
  if $NANCY deletion validate-attestation "$del_incomplete" > "$log" 2>&1; then
    fail "an attestation with a missing scope item was accepted"
  fi
  if $NANCY deletion verify "$del_forged" > "$log" 2>&1; then
    fail "a forged attestation passed signature verification"
  fi
  : > "$log"
  pass "complete order and attestation accepted; incomplete and forged ones rejected"
fi

# 8. Lifecycle demo (Patch 12): illegal steps refused, drift against a status export detected.
begin "lifecycle demo"
bash "$here/lifecycle_demo.sh" > "$log" 2>&1 || fail "the lifecycle demo failed"
case "$(tail -n 1 "$log")" in PASS:*) ;; *) fail "the lifecycle demo did not end with a PASS line" ;; esac
pass "illegal steps refused, drift detected, entries that skip the state machine caught"

# 9. Promotion demo (Patch 13): blocked records need an override and a second approver, refusals
#    write nothing, a promotion written around the gate is found.
begin "promotion demo"
bash "$here/promotion_demo.sh" > "$log" 2>&1 || fail "the promotion demo failed"
case "$(tail -n 1 "$log")" in PASS:*) ;; *) fail "the promotion demo did not end with a PASS line" ;; esac
pass "risky records blocked without an override and a second approver, refusals write nothing"

# 10. Receipt and anchor demo (Patch 14): a receipt fits its file and no other, entries cut off or
#     rewritten behind an anchor are found, the limits are shown. `openssl` plays the time-stamp
#     authority from a throwaway key, so no network is used.
begin "receipt and anchor"
if ! command -v openssl > /dev/null 2>&1; then
  if [ "$STRICT" = 1 ]; then fail "openssl is not installed and NANCY_DEMO_STRICT=1"; fi
  skip "openssl not found (it plays the time-stamp authority in this demo)"
else
  bash "$here/anchor_demo.sh" > "$log" 2>&1 || fail "the receipt and anchor demo failed"
  case "$(tail -n 1 "$log")" in PASS:*) ;; *) fail "the receipt and anchor demo did not end with a PASS line" ;; esac
  pass "receipt fits only its file; entries cut off or rewritten behind an anchor are found"
fi

# 11. Chile regime map (Patch 17): the files validate, a published build holds reviewed rows only
#     (so none of the unreviewed ones), a draft says it is not for publication, and a build
#     repeated from the same files gives the same bytes.
begin "regime map"
{
  $NANCY regime validate &&
    $NANCY regime build --out "$tmp/regime-a" &&
    $NANCY regime build --out "$tmp/regime-b" &&
    diff -r "$tmp/regime-a" "$tmp/regime-b" &&
    $NANCY regime build --include-unreviewed --out "$tmp/regime-draft"
} > "$log" 2>&1 || fail "the regime map does not validate, or a build failed, or two builds differ"
if grep -q '"state": "unreviewed"' "$tmp/regime-a/regime.json"; then
  fail "the published regime file holds a row no lawyer has reviewed (red line 8)"
fi
grep -q 'NOT FOR PUBLICATION' "$tmp/regime-draft/draft.en.html" || fail "the draft page does not say it is not for publication"
[ ! -e "$tmp/regime-a/regime.draft.json" ] || fail "a draft file was written by the published build"
pass "$(grep -m1 -E '^reviewed by a lawyer:' "$log" | sed 's/;.*//'); the draft is marked, the published file holds no unreviewed row"

# 12. Aggregates (Patch 18): a small dataset publishes nothing, a larger one publishes no cell
#     below k, a second run gives the same bytes, a release that would undo an earlier one is
#     refused, and the report is a marked draft.
begin "aggregates"
bash "$here/aggregate_demo.sh" > "$log" 2>&1 || fail "the aggregate demo failed"
case "$(tail -n 1 "$log")" in PASS:*) ;; *) fail "the aggregate demo did not end with a PASS line" ;; esac
pass "no published cell below k, a second run is byte-identical, a release that undoes an earlier one is refused (k is a placeholder: draft)"

elapsed=$SECONDS
echo
if [ "$elapsed" -gt "$BUDGET" ]; then
  echo "FAIL: the demo took ${elapsed}s, over the budget of ${BUDGET}s" >&2
  exit 1
fi
if [ "$skipped" -gt 0 ]; then
  printf 'PASS: %d of %d steps ran, %d skipped (listed above), in %ds (budget %ds)\n' \
    "$((total - skipped))" "$total" "$skipped" "$elapsed" "$BUDGET"
else
  printf 'PASS: all %d steps ran, in %ds (budget %ds)\n' "$total" "$elapsed" "$BUDGET"
fi
