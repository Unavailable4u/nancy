#!/usr/bin/env bash
# Print the SHA-256 of a public page as your machine receives it, ready to paste into a case file
# (cases/public/*.yaml). Run it yourself from a normal connection. Nancy's own code makes no
# network requests (red lines 12 and 13); this script is a helper for a person fetching a public
# page, which red line 13 allows.
#
# The page is downloaded to a temporary file, hashed and deleted: the dataset stores the hash, not
# a copy of the page. A hash only matches again if the page has not changed since, so also ask the
# web archive for a snapshot (the link printed at the end) and paste it into `archive_url`.
set -euo pipefail

if [ "$#" -ne 1 ]; then
  echo "usage: $0 URL" >&2
  exit 2
fi
url=$1
case "$url" in
  https://* | http://*) ;;
  *) echo "error: not an http(s) URL: $url" >&2; exit 2 ;;
esac

tmp=$(mktemp)
trap 'rm -f "$tmp"' EXIT
curl --fail --silent --show-error --location --max-time 60 --output "$tmp" -- "$url"

if command -v sha256sum >/dev/null 2>&1; then
  hash=$(sha256sum "$tmp" | cut -d' ' -f1)
else
  hash=$(shasum -a 256 "$tmp" | cut -d' ' -f1)
fi

echo "retrieved: \"$(date -u +%F)\""
echo "sha256: \"$hash\""
echo "# $(wc -c <"$tmp" | tr -d ' ') bytes hashed; the file has been deleted"
echo "# Ask the web archive for a snapshot, then paste its address into archive_url:"
echo "#   https://web.archive.org/save/$url"
