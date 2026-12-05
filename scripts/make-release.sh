#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-or-later
# Build the release files from the commit that is checked out (Patch 20, docs/release.md):
#
#   nancy-<version>-source.tar.gz   everything git tracks
#   nancy-data-<version>.tar.gz     the public case dataset and the taxonomy, with their licence,
#                                   the files built from the taxonomy, and a checksum list
#   SHA256SUMS                      checksums of the two archives
#
# This script sends nothing. It does not tag, push, upload or ask for a DOI: a person does those.
# The same commit gives the same bytes (with the same git, tar and gzip).
#
#   bash scripts/make-release.sh [OUTPUT_DIR]      (default: dist/, which git ignores)
#   NANCY=/path/to/nancy bash scripts/make-release.sh
set -euo pipefail
export LC_ALL=C
umask 022

die() { echo "make-release: $*" >&2; exit 1; }

cd "$(git rev-parse --show-toplevel)"
out=${1:-dist}
[ -z "$(git status --porcelain)" ] \
  || die "the working tree has changes; commit or remove them, so that the release is exactly one commit"
if [ -d "$out" ] && [ -n "$(ls -A "$out")" ]; then
  die "$out is not empty; a release is never written over another one"
fi

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n 1)
[ -n "$version" ] || die "no version in Cargo.toml"
grep -q "^version: \"\?$version\"\?$" CITATION.cff \
  || die "CITATION.cff does not name version $version"
taxonomy_version=$(cat taxonomy/v0/VERSION)
commit=$(git rev-parse HEAD)
epoch=$(git log -1 --format=%ct)

nancy() {
  if [ -n "${NANCY:-}" ]; then "$NANCY" "$@"; else cargo run --locked --quiet -- "$@"; fi
}

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
name="nancy-data-$version"
data="$work/$name"
mkdir -p "$data"

# Taken from the commit, never from the working tree.
git archive --format=tar HEAD LICENSE-CONTENT CITATION.cff cases/public schemas taxonomy \
  | tar -x -f - -C "$data"

nancy taxonomy validate --path "$data/taxonomy/v0" >/dev/null || die "the taxonomy does not validate"
nancy cases validate --path "$data/cases/public" --taxonomy "$data/taxonomy/v0" >/dev/null \
  || die "the public cases do not validate"
nancy taxonomy build --path "$data/taxonomy/v0" --out "$data/built" >/dev/null

cat > "$data/README.md" <<README
<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Nancy data release $version

- Taxonomy version: $taxonomy_version (draft)
- Source commit: $commit
- Licence of everything in this archive: CC BY 4.0, see \`LICENSE-CONTENT\`. How to cite: \`CITATION.cff\`.

| Folder | What it is |
|---|---|
| \`cases/public/\` | The public case set, coded from public sources. Read its README for the coding rules and limits |
| \`taxonomy/\` | The incident taxonomy, English and Spanish, with its changelog and draft crosswalks |
| \`schemas/\` | The case file schema |
| \`built/\` | Files generated from the taxonomy: incident schema, documentation, Uwazi lists, GlobaLeaks questionnaire |

## Limits

- A small set of hand-picked cases. Counts from it describe these records, not how common anything is.
- The Spanish text has not been reviewed by a native speaker.
- The crosswalks are drafts. Nothing here is legal advice.
- No reporter data is in this release.

Check the files with \`sha256sum -c SHA256SUMS\` from this folder.

## Resumen en español (pendiente de revisión por una persona hablante nativa)

Casos públicos codificados y taxonomía de incidentes, bajo CC BY 4.0. Es un conjunto pequeño
elegido a mano: sus cifras describen estos registros y no la frecuencia de nada. No contiene datos
de personas denunciantes. Nada de esto es asesoría legal.
README

(cd "$data" && find . -type f ! -name SHA256SUMS -print0 | sort -z | xargs -0 sha256sum > "$work/sums")
cp "$work/sums" "$data/SHA256SUMS"

mkdir -p "$out"
git archive --format=tar --prefix="nancy-$version/" HEAD | gzip -n -9 > "$out/nancy-$version-source.tar.gz"
tar --format=gnu --sort=name --mtime="@$epoch" --owner=0 --group=0 --numeric-owner \
  --mode='u=rwX,go=rX' -C "$work" -c -f - "$name" | gzip -n -9 > "$out/$name.tar.gz"
(cd "$out" && sha256sum "nancy-$version-source.tar.gz" "$name.tar.gz" > SHA256SUMS)

echo "release files for version $version (commit $commit) are in $out:"
cat "$out/SHA256SUMS"
echo "Nothing was tagged, pushed or uploaded. Next steps: docs/release.md"
