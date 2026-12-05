# Anchoring the ledger (for the person who runs Nancy)

Decision record: [ADR-0010](../decisions/ADR-0010-evidence-receipts-and-anchoring.md). For receipts of single files, see [evidence-receipts.md](evidence-receipts.md).

## What anchoring is for
The ledger is **tamper-evident**, not tamper-proof ([guarantees](../security/ledger-guarantees.md)). Two things pass `nancy ledger verify` on their own:
1. **Cutting entries off the end.** The shorter file is still a valid chain.
2. **Rewriting the file** and recomputing every hash.

An **anchor** is an outside time-stamp on a ledger head. After one exists, `nancy ledger verify` checks that the anchored entry (its position *and* its hash) is still in the ledger. If the ledger has been cut back past it, or rewritten behind it, the check fails and says which.

It does **not** show that what the entries say happened, who wrote them, or anything about entries added *after* the latest anchor (until the next anchor).

## How it works
`nancy ledger anchor` is **two steps, and Nancy sends nothing** (red lines 12 and 13).

1. `nancy ledger anchor LEDGER --method tsa` writes, in `LEDGER.anchors/`, a three-line **statement** naming the head, and (for `tsa`) a request file. It prints the command to send.
   ```
   nancy-ledger-head v1
   seq: 12
   entry_hash: <64 hex characters>
   ```
   Only the SHA-256 of the statement is ever sent, so the authority learns neither the head nor the length of the ledger.
2. You (or the job below) send the request and get an answer. `nancy ledger anchor LEDGER --method tsa --proof answer.tsr` checks that the answer covers an entry of this ledger and stores it, with a small record, in the anchors folder. Storing the same answer twice does nothing.

The folder holds, for each anchor: `head-<seq>.statement`, the proof (`<seq>-<method>-<12 hex>.tsr|ots`), and its record (`.json`: `seq`, `entry_hash`, the statement's hash, the proof's file name and hash). Files are written with mode 0600; Nancy never overwrites one.

You can rebuild any statement from the ledger yourself, hash it, and compare it with the proof, without Nancy.

## Choosing a route

| | RFC 3161 time-stamp authority (`--method tsa`) | OpenTimestamps (`--method ots`) |
|---|---|---|
| Speed | Seconds | Hours (pending until in a Bitcoin block, then `ots upgrade`) |
| Trust | The authority and its certificate | Nobody once complete; the calendar's word while pending |
| Cost | Depends. FreeTSA is free; a qualified (eIDAS) authority is paid | Free (donation-funded calendars) |
| To verify fully | The authority's CA certificate: `nancy ledger verify --ca-file` | A Bitcoin Core node (pruned is enough): `ots verify` |
| Client | `curl` | the `ots` client (`pip install opentimestamps-client`) |

**Do both**, daily, if you can. The authority gives you an answer now; OpenTimestamps removes the dependence on one company later.

What was and was not checked about each service is in the ADR. FreeTSA: free; the certificate changed in March 2026, so take the **current** one from the site; no uptime or legal promise is stated; its usage policy was not fully read. Look at the policy of whichever authority you pick.

## What `nancy ledger verify` checks for an anchor
For each record in the anchors folder:
- the record is well formed and its `v` is one the program knows;
- the proof file is there, unchanged (its hash matches), and is a receipt of the right method;
- the proof covers the statement for the recorded `(seq, entry_hash)`;
- the ledger still has an entry at that `seq` **with that `entry_hash`**. A ledger shorter than `seq` is reported as **truncated** (`the ledger ends at seq 3, but an anchor covers seq 5: 2 entries have been removed from the end`); a different hash is reported as a **rewrite**;
- with `--ca-file`, the signature of every time-stamp token (`openssl ts -verify`). Without `--ca-file` the output says so: tokens are read, not checked. **With `--ca-file` the command fails unless at least one token's signature was checked**, and the line saying which cuts are detected names the latest checked token; OpenTimestamps proofs do not count.
- Asking for a check (`--anchors` or `--ca-file`) when there is nothing to check is a failure, not a pass.

For OpenTimestamps proofs, Nancy checks the structure and reports `pending` or the Bitcoin block height the proof claims. **It does not check that claim against Bitcoin.** Run `ots verify -d <statement hash> proof.ots` on a machine with a node to do that.

## The weak point: the anchors folder
The anchors folder sits next to the ledger. Someone who can rewrite the ledger can, in the same breath, replace the folder with a shorter or different matching one, or delete it. Then a bare `nancy ledger verify` passes with only the note `no anchors found at …` (with `--ca-file` or `--anchors` it fails).

Two things close this, and **you should use at least one**:
1. **`--ca-file`.** Tokens must carry the real authority's signature. Someone without the authority's key cannot make a token for a different head. They *can* put back an older, genuine token and a ledger cut to match it, which is why you also want the next point.
2. **A copy of the folder kept where the ledger's host cannot reach it**, for example another organisation's server, a lawyer's drive, or a USB stick. Check with `nancy ledger verify LEDGER --anchors /that/copy`. The job below copies the folder for you (`OFFSITE`); the copy only grows.

The demo ([`examples/anchor_demo.sh`](../../examples/anchor_demo.sh)) runs each case: a cut ledger caught by its anchors; a swapped ledger caught; the folder deleted (passes, with the note); the same cut caught by the off-site copy; and a wrong authority certificate refused.

## The periodic job
[`examples/anchor_job.sh`](../../examples/anchor_job.sh) is a short bash script. It is an **example, not a service**: copy it, read it, and change it.

It does, in order:
1. Verifies the ledger and its existing anchors. **If that fails, nothing is sent**: a time-stamp on a damaged head would make the damage look official. It exits 1.
2. Stamps the head with the authority (`AUTHORITY_URL`) once per head. No new entry since the last run means nothing is sent.
3. With `OTS=1`: stamps with OpenTimestamps, and tries `ots upgrade` on a *copy* of every stored proof. A finished proof is stored as a new file beside the pending one (the pending file is never edited, because Nancy checks its hash).
4. Verifies again and, with `OFFSITE`, copies new files there (`cp -n`: it never overwrites or deletes).

Settings are environment variables; the top of the script lists them.

```
LEDGER=/srv/nancy/case.ledger.jsonl \
AUTHORITY_URL=<the address your authority gives for RFC 3161 requests> \
CA_FILE=/srv/nancy/authority-ca.pem \
OFFSITE=/mnt/other-organisation/nancy-anchors \
OTS=1 \
bash /opt/nancy/examples/anchor_job.sh
```

### cron (daily at 03:10)
```
10 3 * * *  LEDGER=/srv/nancy/case.ledger.jsonl AUTHORITY_URL=... CA_FILE=/srv/nancy/authority-ca.pem OFFSITE=/mnt/other/anchors OTS=1 /usr/bin/bash /opt/nancy/examples/anchor_job.sh >> /var/log/nancy-anchor.log 2>&1
```

### systemd timer
`/etc/systemd/system/nancy-anchor.service`:
```
[Unit]
Description=Anchor the Nancy ledger head

[Service]
Type=oneshot
User=nancy
Environment=LEDGER=/srv/nancy/case.ledger.jsonl
Environment=AUTHORITY_URL=...
Environment=CA_FILE=/srv/nancy/authority-ca.pem
Environment=OFFSITE=/mnt/other/anchors
Environment=OTS=1
ExecStart=/usr/bin/bash /opt/nancy/examples/anchor_job.sh
```
`/etc/systemd/system/nancy-anchor.timer`:
```
[Unit]
Description=Daily anchor of the Nancy ledger

[Timer]
OnCalendar=*-*-* 03:10:00
Persistent=true

[Install]
WantedBy=timers.target
```
Then `systemctl enable --now nancy-anchor.timer`. A failed run leaves the service in a failed state; `systemctl status nancy-anchor.service` shows why. **Someone must look at failures.** A job that fails quietly for a month is the same as no anchoring.

### Cost of a run
A request of 59 bytes and an answer of about 1.5 KB, once a day, per method. OpenTimestamps calendars are donation-funded: be a considerate user (once a day, not once a minute).

## Checking by hand
```
nancy ledger verify LEDGER --ca-file authority-ca.pem            # chain + anchors + signatures
nancy ledger verify LEDGER --anchors /off-site/copy --ca-file …   # against the copy you trust
nancy ledger head LEDGER                                          # seq and entry_hash
```
`nancy ledger verify` exit codes: 0 means every rule held; 1 means one failed and the first one is named.

## Limits, in plain words
- An anchor shows a head **existed by** a time. It does not show the ledger's contents are true.
- Entries after the latest anchor are not covered until the next one. A daily job leaves a day-long gap; run it after a release or a significant event if that matters.
- OpenTimestamps proofs are only fully checked with a Bitcoin node. Until then they are a claim.
- A free authority gives no promise it will exist next year. Keep the tokens you already have, and the CA certificate that goes with each.
- How a court would weigh any of this is an **open question** for Kamanau's lawyers (questions 10 and 39).
