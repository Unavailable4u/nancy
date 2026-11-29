#!/usr/bin/env bash
# Regenerate docs/research/third-party-licenses.md from Cargo.lock.
set -euo pipefail
out=docs/research/third-party-licenses.md
mkdir -p "$(dirname "$out")"
{
  cat <<'HDR'
# Third-party licences

Generated from `Cargo.lock` with `cargo tree`. Re-generate whenever dependencies change (see PATCH-00, step 9).
Check each licence against Nancy's own licence (ADR-0001) before shipping a release.

| Crate | Version | Licence |
|---|---|---|
HDR
  cargo tree --locked --target all --edges normal,build --prefix none --format "{p}|{l}" \
    | grep -v '^nancy ' \
    | sed -E 's/ \(\*\)//; s/ \(proc-macro\)//' \
    | sort -u \
    | sed -E 's/^([^ ]+) v([^|]+)\|(.*)$/| \1 | \2 | \3 |/'
} > "$out"
echo "wrote $out"
