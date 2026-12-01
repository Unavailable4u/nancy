#!/usr/bin/env bash
# Run every synthetic demo, in order, and stop at the first that does not pass.
#
#   bash examples/demo_all.sh                    uses `nancy` from PATH
#   NANCY="cargo run --quiet --" bash examples/demo_all.sh
#
# Each demo is synthetic, works in its own temporary directory and writes nothing to the
# repository. Add one line here for each new demo.
set -euo pipefail

here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export NANCY=${NANCY:-nancy}

for demo in ledger_demo.sh shred_demo.sh; do
  printf '\n######## %s\n' "$demo"
  bash "$here/$demo"
done

printf '\nALL DEMOS PASSED\n'
