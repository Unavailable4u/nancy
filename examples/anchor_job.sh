#!/usr/bin/env bash
# Periodic job: anchor the head of a Nancy ledger outside the machine that holds it (Patch 14).
#
#   LEDGER=/srv/nancy/case.ledger.jsonl AUTHORITY_URL=https://tsa.example/tsr \
#     CA_FILE=/srv/nancy/authority-ca.pem bash examples/anchor_job.sh
#
# This script, not Nancy, does the sending. Nancy opens no network connections (red lines 12, 13);
# `curl` and `ots` are run by whoever runs this job, and they see only a SHA-256 of a three-line
# statement about the head (never the ledger, and not the head hash itself).
#
# Settings (environment):
#   LEDGER         required. The ledger file.
#   AUTHORITY_URL  an RFC 3161 time-stamp authority's address. Without it the TSA route is skipped.
#   CA_FILE        the authority's CA certificate (PEM). Strongly advised: without it, a stored
#                  token is only read, not checked, so the verify step is weaker.
#   TSA_UNTRUSTED  intermediate certificates the tokens do not carry (optional; needs CA_FILE).
#   OTS            set to 1 to also stamp with OpenTimestamps (needs the `ots` client) and to
#                  upgrade pending proofs. The upgrade needs the network, not a Bitcoin node;
#                  *verifying* the result against Bitcoin needs a node and is not done here.
#   ANCHORS        where anchors are kept. Default: LEDGER.anchors
#   OFFSITE        a folder (a mounted share, a synced drive, a USB stick) to copy the anchors to
#                  after each run. Keep a copy somewhere the ledger's host cannot reach: this is
#                  what stops someone who rewrites the ledger from replacing the anchors too.
#   NANCY          the nancy command. Default: nancy
#
# Order of work, and why:
#   1. Verify the ledger and the existing anchors. A ledger that does not verify is NOT anchored:
#      a time-stamp on a damaged head would make the damage look official. Exit 1, nothing sent.
#   2. Stamp the head, once per method per head. No new entry since last time: nothing to do.
#   3. Upgrade pending OpenTimestamps proofs and store the finished ones next to the pending ones.
#   4. Verify again, then copy the anchors off site.
#
# Run it from cron, a systemd timer, or by hand. Exit status 0 means every step that was asked for
# worked. Anything else needs a person to look.
set -euo pipefail

NANCY=${NANCY:-nancy}
: "${LEDGER:?set LEDGER to the ledger file}"
ANCHORS=${ANCHORS:-$LEDGER.anchors}
AUTHORITY_URL=${AUTHORITY_URL:-}
CA_FILE=${CA_FILE:-}
TSA_UNTRUSTED=${TSA_UNTRUSTED:-}
OTS=${OTS:-0}
OFFSITE=${OFFSITE:-}

nancy() { $NANCY "$@"; }
log() { printf '%s anchor-job: %s\n' "$(date -u +%Y-%m-%dT%H:%M:%SZ)" "$*"; }
die() { log "$*" >&2; exit 1; }

if [[ -z $AUTHORITY_URL && $OTS != 1 ]]; then
  die "nothing to do: set AUTHORITY_URL (time-stamp authority) and/or OTS=1"
fi
if [[ -z $CA_FILE && -n $AUTHORITY_URL ]]; then
  log "warning: CA_FILE is not set, so time-stamp signatures will not be checked" >&2
fi

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# True when the folder holds at least one stored anchor matching the glob.
stored_any() { compgen -G "$ANCHORS/$1" >/dev/null 2>&1; }

verify() {
  # `nancy ledger verify` fails when --anchors or --ca-file is given and there is nothing to check,
  # so each is passed only when it has something to do. The first run has no anchors yet. With a
  # time-stamp authority configured, any stored anchor means there should be a token to check; a
  # folder with proofs but no token then fails, which is what a replaced folder looks like.
  local args=()
  if stored_any '*.json'; then
    args+=(--anchors "$ANCHORS")
    if [[ -n $CA_FILE ]] && { [[ -n $AUTHORITY_URL ]] || stored_any '*-tsa-*.json'; }; then
      args+=(--ca-file "$CA_FILE")
      if [[ -n $TSA_UNTRUSTED ]]; then args+=(--untrusted "$TSA_UNTRUSTED"); fi
    fi
  fi
  nancy ledger verify "$LEDGER" "${args[@]}"
}

# ---- 1. Do not anchor what does not verify -------------------------------------------------------
if ! verify >"$work/verify.out" 2>&1; then
  cat "$work/verify.out" >&2
  die "the ledger or its anchors do not verify; nothing was sent. Look at this before anything else."
fi
log "ledger and existing anchors verify"

head_out=$(nancy ledger head "$LEDGER")
seq=$(printf '%s\n' "$head_out" | sed -n 's/^seq: //p')
[[ $seq =~ ^[0-9]+$ ]] || die "could not read the head's seq from: $head_out"
padded=$(printf '%010d' "$seq")
log "head is seq $seq"

# True when an anchor of this method already exists for this head.
already() { compgen -G "$ANCHORS/$padded-$1-*.json" >/dev/null 2>&1; }

# ---- 2a. RFC 3161 time-stamp authority -----------------------------------------------------------
if [[ -n $AUTHORITY_URL ]]; then
  if already tsa; then
    log "head $seq already has a time-stamp token; nothing new to stamp"
  else
    nancy ledger anchor "$LEDGER" --method tsa --anchors "$ANCHORS" >"$work/step1.out"
    request="$ANCHORS/head-$padded.tsq"
    [[ -f $request ]] || die "expected the request at $request"
    # The only thing sent: the 59-byte request, which holds a SHA-256 and nothing else.
    curl --silent --show-error --fail --max-time 60 \
      -H 'Content-Type: application/timestamp-query' \
      --data-binary "@$request" "$AUTHORITY_URL" -o "$work/answer.tsr" \
      || die "the time-stamp authority did not answer; the request is kept at $request, run again later"
    nancy ledger anchor "$LEDGER" --method tsa --anchors "$ANCHORS" --proof "$work/answer.tsr" >"$work/step2.out" \
      || { cat "$work/step2.out" >&2; die "the authority's answer was refused (see above)"; }
    log "stored a time-stamp token for head $seq"
  fi
fi

# ---- 2b. OpenTimestamps --------------------------------------------------------------------------
if [[ $OTS == 1 ]]; then
  command -v ots >/dev/null 2>&1 || die "OTS=1 but the \`ots\` client is not installed"
  if already ots; then
    log "head $seq already has an OpenTimestamps proof; nothing new to stamp"
  else
    nancy ledger anchor "$LEDGER" --method ots --anchors "$ANCHORS" >"$work/ots1.out"
    statement="$ANCHORS/head-$padded.statement"
    [[ -f $statement ]] || die "expected the statement at $statement"
    # `ots stamp` writes FILE.ots next to the file. If an earlier run stopped half way it is there.
    if [[ ! -f $statement.ots ]]; then
      ots stamp "$statement" || die "ots stamp failed; run again later"
    fi
    nancy ledger anchor "$LEDGER" --method ots --anchors "$ANCHORS" --proof "$statement.ots" >"$work/ots2.out" \
      || { cat "$work/ots2.out" >&2; die "the OpenTimestamps proof was refused (see above)"; }
    log "stored a PENDING OpenTimestamps proof for head $seq"
  fi

  # ---- 3. Upgrade pending proofs --------------------------------------------------------------
  # Work on copies: a stored proof is never edited in place, because Nancy checks its hash. A
  # finished proof is stored as a new file beside the pending one.
  upgraded=0
  shopt -s nullglob
  for stored in "$ANCHORS"/*-ots-*.ots; do
    copy="$work/$(basename "$stored")"
    cp "$stored" "$copy"
    ots upgrade "$copy" >"$work/upgrade.out" 2>&1 || true
    if ! cmp -s "$stored" "$copy"; then
      nancy ledger anchor "$LEDGER" --method ots --anchors "$ANCHORS" --proof "$copy" >/dev/null \
        && { upgraded=$((upgraded + 1)); log "stored an upgraded proof for $(basename "$stored")"; }
    fi
  done
  shopt -u nullglob
  log "upgraded $upgraded OpenTimestamps proof(s)"
fi

# ---- 4. Check again, then keep a copy out of reach of the ledger's host --------------------------
verify >"$work/verify2.out" 2>&1 || { cat "$work/verify2.out" >&2; die "verification failed after anchoring"; }
sed -n '/anchor/p' "$work/verify2.out"

if [[ -n $OFFSITE ]]; then
  mkdir -p "$OFFSITE"
  # Copy, never delete: the off-site folder should only ever grow.
  cp -n "$ANCHORS"/* "$OFFSITE"/ 2>/dev/null || true
  log "anchors copied to $OFFSITE"
else
  log "note: OFFSITE is not set. Without a copy kept elsewhere, someone who can rewrite the ledger can replace the anchors too."
fi
log "done"
