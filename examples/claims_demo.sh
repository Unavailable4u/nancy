#!/usr/bin/env bash
# Claims-diff feed demo (Patch 16): two versions of an INVENTED policy in a throwaway git
# repository, tagged by hand, compared, reviewed, published, corrected. No network, no real company.
# The "reviewer" here is this script filling a CSV; in real use a person does that.
#
#   NANCY=./target/debug/nancy bash examples/claims_demo.sh [OUTPUT_DIR]
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
NANCY=${NANCY:-nancy}
if [[ $NANCY != *" "* && $NANCY == */* && $NANCY != /* ]]; then NANCY="$PWD/${NANCY#./}"; fi

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT
out=${1:-$tmp/site}
[[ $out == /* ]] || out="$PWD/$out"
cd "$root"

repo="$tmp/versions"
doc="Example Product/Privacy Policy"
file="$repo/$doc.md"
mkdir -p "$(dirname "$file")"
git init -q "$repo"
commit() {
  git -C "$repo" add -A
  GIT_AUTHOR_DATE="$1T12:00:00Z" GIT_COMMITTER_DATE="$1T12:00:00Z" \
    git -C "$repo" -c user.name=demo -c user.email=demo@example.invalid -c commit.gpgsign=false \
    commit -q --no-verify -m "version $1"
}

# Tag the current text with `nancy tagging`, accepting every proposal, into $1.
tag_current() {
  local tags=$1 work="$tmp/tagging-$(basename "$1" .json)"
  mkdir -p "$work"
  printf '%s' "$2" > "$work/answer.json"
  $NANCY tagging import --doc "$doc" --language en --versions "$repo" --output "$work/answer.json" \
    --model "invented-for-the-demo" --model-version 1 --hosting local --proposals "$work/runs" >/dev/null
  $NANCY tagging review-export --proposals "$work/runs" --out "$work/review.csv" >/dev/null
  sed '2,$ s/,,,$/,accept,,maintainer/' "$work/review.csv" > "$work/decided.csv"
  $NANCY tagging publish --review "$work/decided.csv" --proposals "$work/runs" --versions "$repo" \
    --out "$tags" >/dev/null
}

printf '# Privacy Policy\n\nWe do not sell your data.\n\nYou can ask us to delete your account.\n' > "$file"
commit 2026-01-10
tag_current "$tmp/tags-old.json" '{"tags":[
  {"tag":"sale_or_sharing","quote":"We do not sell your data."},
  {"tag":"deletion_rights","quote":"You can ask us to delete your account."}]}'

printf '# Privacy Policy\n\nWe do not sell your data, except to research partners.\n\nYou can ask us to delete your account.\n\nWe use your recordings to train our models.\n' > "$file"
commit 2026-03-05
tag_current "$tmp/tags-new.json" '{"tags":[
  {"tag":"sale_or_sharing","quote":"We do not sell your data, except to research partners."},
  {"tag":"deletion_rights","quote":"You can ask us to delete your account."},
  {"tag":"model_training","quote":"We use your recordings to train our models."}]}'

$NANCY claims draft --versions-repo "$repo" --doc "$doc" \
  --tags "$tmp/tags-old.json" --tags "$tmp/tags-new.json" --drafts "$tmp/drafts"
$NANCY claims review-export --drafts "$tmp/drafts" --out "$tmp/claims.csv" >/dev/null

# Before anyone decides, nothing is published.
approve() {
  $NANCY claims approve --review "$1" --drafts "$tmp/drafts" --versions-repo "$repo" \
    --versions-url https://example.invalid/versions --entries "$tmp/entries" --date 2026-03-06
}
approve "$tmp/claims.csv"
[ ! -e "$tmp/entries" ] || { echo "FAIL: an unreviewed change was published" >&2; exit 1; }

sed -e '/,sale_or_sharing,changed,/ s/,,,,,,,$/,publish,softened,"The sentence on sale now states an exception for research partners.","La frase sobre venta ahora indica una excepción para socios de investigación.",,,maintainer/' \
    -e '/,model_training,added,/ s/,,,,,,,$/,publish,added,"A sentence says recordings are used to train models.","Una frase dice que las grabaciones se usan para entrenar modelos.",,,maintainer/' \
    "$tmp/claims.csv" > "$tmp/claims-decided.csv"
approve "$tmp/claims-decided.csv"

first=$(ls "$tmp/entries" | head -n 1)
$NANCY claims correct --entries "$tmp/entries" --id "${first%.json}" \
  --note-en "Demo correction: the summary was made more precise." \
  --note-es "Corrección de ejemplo: se precisó el resumen." \
  --summary-en "The tagged passage differs between the two versions cited." \
  --summary-es "El pasaje etiquetado difiere entre las dos versiones citadas." \
  --role maintainer --date 2026-03-07 >/dev/null

$NANCY claims build --entries "$tmp/entries" --out "$out" \
  --site-url https://example.invalid/claims --contact mailto:corrections@example.invalid

grep -q "research partners" "$out/feed.en.xml"
grep -q "socios de investigación" "$out/feed.es.xml"
grep -q "Demo correction" "$out/corrections.html"
echo "PASS: nothing unreviewed was published; two reviewed changes are in both feeds, one corrected in public"
