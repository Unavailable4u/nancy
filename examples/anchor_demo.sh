#!/usr/bin/env bash
# Synthetic demo of evidence receipts and ledger anchoring (Patch 14).
#
#   bash examples/anchor_demo.sh                     uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/anchor_demo.sh
#
# Nancy sends nothing over a network. A person sends the request to a time-stamp authority; here
# `openssl` plays the authority from a throwaway key, so the demo needs no network and no real
# authority, and its "times" mean nothing. Needs `openssl` and `bash`.
#
# Everything is synthetic and lives in a temporary directory that is deleted on exit, the
# authority's key included. The script exits non-zero if anything does something unexpected, and
# its last line is "PASS: ..." when every step behaved as documented.
set -euo pipefail

NANCY=${NANCY:-nancy}
# A relative path to the binary must still work after a `cd`.
if [[ $NANCY != *" "* && $NANCY == */* && $NANCY != /* ]]; then NANCY="$PWD/${NANCY#./}"; fi
command -v openssl >/dev/null 2>&1 || { echo "needs openssl to play the time-stamp authority" >&2; exit 77; }
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
ledger="$tmp/demo.ledger.jsonl"
anchors="$ledger.anchors"
commitment=b3cc0475bb78a5026098858e9889acf666d31062d513d303314eca31d36e72f2

say() { printf '\n== %s\n' "$*"; }
nancy() { $NANCY "$@"; }
fail() { echo "FAIL: $*"; exit 1; }
expect_fail() { if "$@" >"$tmp/out" 2>&1; then cat "$tmp/out"; fail "this should have failed: $*"; fi; sed 's/^/   | /' "$tmp/out"; }
append() { local c; c=$(nancy ledger new-case-id); for _ in $(seq "$1"); do
  nancy ledger append "$ledger" --case-id "$c" --event triaged --role system --commitment "$commitment" >/dev/null; done; }

# ---- a throwaway time-stamp authority: CA, signer, and the configuration `openssl ts` wants ----
authority="$tmp/authority"
mkdir "$authority"
(
  cd "$authority"
  openssl ecparam -name prime256v1 -genkey -noout -out ca.key 2>/dev/null
  openssl req -x509 -new -key ca.key -sha256 -days 30 -subj "/CN=Nancy demo CA (not a real authority)" -out ca.crt
  openssl ecparam -name prime256v1 -genkey -noout -out tsa.key 2>/dev/null
  openssl req -new -key tsa.key -subj "/CN=Nancy demo TSA (not a real authority)" -out tsa.csr
  printf '[v3]\nbasicConstraints = CA:FALSE\nkeyUsage = critical, digitalSignature\nextendedKeyUsage = critical, timeStamping\n' > ext.cnf
  openssl x509 -req -in tsa.csr -CA ca.crt -CAkey ca.key -CAcreateserial -days 30 -sha256 -extfile ext.cnf -extensions v3 -out tsa.crt 2>/dev/null
  echo 01 > serial
  cat > tsa.cnf <<EOF
[ tsa ]
default_tsa = t
[ t ]
dir = $authority
serial = \$dir/serial
crypto_device = builtin
signer_cert = \$dir/tsa.crt
certs = \$dir/ca.crt
signer_key = \$dir/tsa.key
signer_digest = sha256
default_policy = 1.2.3.4.1
digests = sha256
accuracy = secs:1
ordering = yes
tsa_name = yes
ess_cert_id_chain = no
ess_cert_id_alg = sha256
EOF
) >/dev/null
ca="$authority/ca.crt"
# What the person's `curl` does, done locally: the request goes in, the signed answer comes out.
authority_answers() { openssl ts -reply -config "$authority/tsa.cnf" -queryfile "$1" -out "$2" 2>/dev/null; }

say "1. A receipt for a file, without giving the file to anyone"
printf 'synthetic evidence: a screenshot, say\n' > "$tmp/evidence.txt"
hash=$(nancy receipt hash "$tmp/evidence.txt" 2>/dev/null)
echo "sha256: $hash   (the file was read in pieces; only this was kept)"
(cd "$tmp" && nancy receipt stamp "$hash" --method tsa --request-out evidence.tsq >/dev/null)
authority_answers "$tmp/evidence.tsq" "$tmp/evidence.tsr"
nancy receipt stamp "$hash" --method tsa --response "$tmp/evidence.tsr" --out "$tmp/receipt.tsr" | sed -n 1,3p
nancy receipt verify "$tmp/receipt.tsr" "$tmp/evidence.txt" --ca-file "$ca" | grep -E '^(result|signature)'

say "2. The same receipt does not fit a changed file"
printf 'synthetic evidence: a screenshot, say!\n' > "$tmp/changed.txt"
expect_fail nancy receipt verify "$tmp/receipt.tsr" "$tmp/changed.txt"

say "3. A ledger of five entries, and its head anchored"
nancy ledger init "$ledger" >/dev/null
append 4
nancy ledger anchor "$ledger" --method tsa | sed -n 1,3p
authority_answers "$anchors/head-0000000004.tsq" "$tmp/head.tsr"
nancy ledger anchor "$ledger" --method tsa --proof "$tmp/head.tsr" | sed -n 1,2p
nancy ledger verify "$ledger" --ca-file "$ca" | grep -E 'entries|anchors|latest'
cp "$ledger" "$tmp/full.ledger.jsonl"
cp -r "$anchors" "$tmp/anchors-copy"   # a copy kept somewhere the ledger's host cannot reach

say "4. Entries added after the anchor are fine"
append 2
nancy ledger verify "$ledger" --ca-file "$ca" | grep -E 'entries|latest'

say "5. Entries cut off the end, back past the anchor: the chain alone cannot see this; the anchor can"
head -n 3 "$tmp/full.ledger.jsonl" > "$ledger"
cp "$ledger" "$tmp/bare.ledger.jsonl"   # the same cut ledger, with no anchors beside it
echo "the chain alone (no anchors beside the file):"
nancy ledger verify "$tmp/bare.ledger.jsonl" | sed -n 1p
echo "with the anchors:"
expect_fail nancy ledger verify "$ledger"

say "6. A different, perfectly valid ledger put in its place"
other="$tmp/other.ledger.jsonl"
nancy ledger init "$other" >/dev/null
c=$(nancy ledger new-case-id)
for _ in 1 2 3 4; do nancy ledger append "$other" --case-id "$c" --event reported --role system --commitment "$commitment" >/dev/null; done
cp "$other" "$ledger"
expect_fail nancy ledger verify "$ledger"

say "7. Deleting the anchor folder hides the cut, unless a copy was kept elsewhere"
head -n 3 "$tmp/full.ledger.jsonl" > "$ledger"
rm -r "$anchors"
nancy ledger verify "$ledger" | grep -E 'no anchors found' >/dev/null || fail "expected the 'no anchors found' note"
echo "   (passes, with a note that nothing was checked: this is the limit)"
expect_fail nancy ledger verify "$ledger" --anchors "$tmp/anchors-copy"

say "8. A time-stamp signature from another authority is not accepted"
cp "$tmp/full.ledger.jsonl" "$ledger"; cp -r "$tmp/anchors-copy" "$anchors"
stranger="$tmp/stranger"; mkdir "$stranger"
openssl ecparam -name prime256v1 -genkey -noout -out "$stranger/k" 2>/dev/null
openssl req -x509 -new -key "$stranger/k" -sha256 -days 30 -subj "/CN=Someone else" -out "$stranger/ca.crt"
expect_fail nancy ledger verify "$ledger" --ca-file "$stranger/ca.crt"

echo
echo "PASS: receipt matches its file and no other; entries cut off or rewritten behind an anchor are caught; a copy of the anchors and the authority's certificate are what stop the folder being replaced"
