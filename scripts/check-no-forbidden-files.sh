#!/usr/bin/env bash
# Red lines 6 and 16: .gitignore can be bypassed with `git add -f`, so check what git tracks.
set -euo pipefail
bad=$(git ls-files | grep -E '(^data/private/|\.key$|\.pem$|(^|/)\.env|(^|/)keystore/|(^|/)payloads/|\.kek$|\.enc$|\.shredded$|(^|/)(keystore|payloads)\.meta$|(^|/)keystore\.retired$|(^|/)ledger\.jsonl$|\.ledger\.jsonl$|\.anchors/|\.(sqlite|db)$)' || true)
if [ -n "$bad" ]; then
  echo "Tracked files that must never be committed:"; echo "$bad"; exit 1
fi
echo "ok: no forbidden tracked files"
