# ADR-0010: Evidence receipts and ledger anchoring

- **Status:** proposed. **Not signed off.** Two choices below (Nancy stays offline, and the stamp is a two-step hand-off) were made by the drafter, not by the patch guide, and are flagged for the maintainer. The legal weight of a receipt is an open question for Kamanau's lawyers.
- **Date:** 2026-12-02
- **Decided by:** maintainer, on review of the Patch 14 pull request. Drafted with AI assistance (see the PR).

## Context
The [Patch 14 guide](../patches/PATCH-14-evidence-receipts.md) fixes three things: the file never leaves the user's machine and only its hash does; two routes are documented (OpenTimestamps and an RFC 3161 time-stamp authority) and the trade-offs recorded; docs first, then a small CLI that is not a product.

It has two jobs.

1. **A receipt for a file.** A person proves a file existed by a time, without giving Nancy the file.
2. **An anchor for the ledger.** [Patch 06](ADR-0003-ledger-format.md) says plainly that cutting entries off the end of the ledger leaves a shorter, valid chain, and that rewriting the whole file and recomputing every hash also verifies. An external time-stamp on a head defeats both, as long as the stamp is out of reach of whoever edits the ledger.

What the repository already held:
- `nancy ledger head`, which prints `seq` and `entry_hash`, and a verifier that checks the chain rules.
- **Red lines 12 and 13:** Nancy opens no network connections (`cargo deny` bans the HTTP crates), and red line 2: no content is kept.
- A research note that OpenTimestamps verification needs a Bitcoin node, that its "alpha" label dates from 2016, and that RFC 3161 has free authorities ([`verified-facts.md`](../research/verified-facts.md)). Patch 14 step 1 asks for these to be re-read.

## What was re-read (2 Dec 2026)

| Question | OpenTimestamps | RFC 3161 time-stamp authority |
|---|---|---|
| **Cost** | Free. The calendar servers are "free to use" and "rely on donations" (opentimestamps.org). The Bitcoin fee is paid by the calendars, not by the user. | The authority sets it. FreeTSA is free. Commercial and qualified (eIDAS) authorities are paid products. |
| **Who is trusted** | Nobody in particular, once the proof is complete: it ends in a Bitcoin block header. While it is *pending* it rests on the calendar server's promise. | The authority and its signing certificate. If the authority's key is later stolen or the authority is compromised, its old tokens are weaker. |
| **What is needed to verify** | A Bitcoin Core node (a pruned one is enough) for the `ots verify` command. Without one the verifier must trust somebody else's view of the chain. | The authority's CA certificate and `openssl ts -verify`. Nothing else. |
| **How long until it counts** | Hours: a proof is *pending* until the calendar's transaction is in a Bitcoin block, then `ots upgrade` completes it. | Immediately: the answer is the proof. |
| **What the client takes** | `ots stamp` takes a **file**. It has no option for a bare digest (checked with `ots stamp --help`, client 0.8.0, library 0.5.0). `ots verify` does have `-d DIGEST`. | A request for a digest (`openssl ts -query -digest`) and a plain HTTP POST. |
| **Status** | The client's README calls it "production software that has been in use for many years". The "alpha" label of the 2016 announcement is out of date. | A standard (RFC 3161) with many implementations. |
| **What the server sees** | The calendar sees a digest and the requester's address. | The authority sees a digest and the requester's address. FreeTSA's usage policy was not fully read. |

Two facts worth keeping from the FreeTSA site: its certificate was replaced in March 2026 (the old `tsa.crt` expired; timestamps from 16 March 2026 chain to a certificate valid to February 2040), so a verifier needs the *current* certificate; and the site states no uptime or legal-validity promise. A free service gives no guarantee.

**Rule of thumb recorded in the guides.** Use a time-stamp authority when the proof is needed at once, or when the person cannot run a Bitcoin node and accepts trusting the authority. Use OpenTimestamps when the proof must not depend on one company, and a few hours' wait is acceptable. For the ledger, **doing both** costs a few minutes a day and is the stronger choice.

## Options considered

**Where Nancy talks to the time-stamping party**
- Nancy makes the HTTP request itself. Refused: it breaks red lines 12 and 13, which are the reason the tool can be run on a machine that holds a case ledger.
- Nancy calls `ots` or `curl` as a child process. Refused: it is the same network access with extra steps, and it would hide it from the ban in `cargo deny`.
- **Chosen: two steps, and Nancy sends nothing.** Step 1 writes the request (a `.tsq` file, or a statement file for `ots`) and prints the exact `curl` or `ots` command to run. The person, or their scheduled job, runs it. Step 2 takes the answer, checks that it covers the right hash, and keeps it. *This is the drafter's choice, not the guide's. It makes the periodic job a shell script around Nancy instead of a Nancy subcommand.*

**What to stamp when anchoring a ledger head**
- The head's `entry_hash` directly. Refused: `ots stamp` cannot take a bare digest, and `openssl ts -query` wants a file or `-digest`. Two tools with two input shapes.
- **Chosen: a three-line statement file**, written by Nancy, that names the head:
  ```
  nancy-ledger-head v1
  seq: 12
  entry_hash: <64 lowercase hex characters>
  ```
  The SHA-256 of that file is what is stamped. Anyone holding the ledger can rebuild the statement for any entry and hash it, so a receipt can be checked without trusting Nancy. Only the hash leaves the machine, not the statement, so the length of the ledger is not disclosed. The first line stops it being mistaken for any other file.

**How much of a receipt Nancy reads itself**
- Check signatures and Bitcoin attestations in Nancy. Refused: that is a cryptographic stack (CMS, X.509 chains, Bitcoin headers) and a place for bugs. A hand-written verifier that is wrong is worse than none.
- Trust the file and say nothing. Refused: it would "verify" a forged token.
- **Chosen: read the structure, and hand the signature to the tool everyone else uses.**
  - *RFC 3161:* a small DER reader (under 300 lines; refuses indefinite lengths, lengths over four bytes and high tag numbers) extracts the digest, the time and the grant status. With `--ca-file`, Nancy runs `openssl ts -verify -digest …` (no shell; the reason line is cleaned of control characters) and requires `Verification: OK`. Without `--ca-file` the output says, in so many words, `signature: NOT CHECKED`.
  - *OpenTimestamps:* a bounded parser walks the operation tree and lists the attestations (Bitcoin block heights, pending calendars). It **does not** check a Bitcoin attestation against the chain: that is `ots verify`, which needs a node. The output says so.

**How the ledger verifier uses anchors**
- Anchors inside the ledger as a new event type. Refused: a format change (ADR-0003 has a closed list of event types) and it puts external data in the thing being protected.
- **Chosen: a folder next to the ledger**, `<ledger>.anchors/`, holding for each anchor the statement, the proof and a small JSON record (`seq`, `entry_hash`, the statement's hash, the proof's file name and hash). `nancy ledger verify` then checks, for each anchor: the record is well formed; the proof file is there and unchanged; the proof is about this statement; the anchored `(seq, entry_hash)` is still in the ledger at that position. If the ledger is shorter than `seq`, that is **truncation**, and the command exits 1 and says so. If the entry at `seq` is different, that is a **rewrite**.

## Decision

### Commands
- `nancy receipt hash FILE` streams the file (64 KiB at a time, `-` for standard input, directories refused) and prints the SHA-256 on standard output. On standard error: how many bytes were read, and that the file was not copied and its name was not recorded. Nothing is written. This is the test for red line 2's "keeps only its hash" (`tests/receipt_cli.rs`).
- `nancy receipt stamp HASH --method tsa|ots`
  - `tsa`, step 1: writes `<first 16 hex>.tsq` (or `--request-out`), never overwriting, and prints the `curl` command with `$AUTHORITY_URL` left for the person to set. The request is 59 bytes and **byte-identical** to `openssl ts -query -sha256 -no_nonce -cert` (a test).
  - `tsa`, step 2: `--response answer.tsr --out receipt.tsr` checks the answer is a *granted* response *for this hash* and keeps it.
  - `ots`: explains how to run `ots stamp` on the file (the client takes only files), then `--response FILE.ots --out receipt.ots` checks and keeps the proof.
- `nancy receipt verify RECEIPT FILE [--ca-file CA]` hashes the file, compares it with the receipt, prints the time the receipt states, and exits **1 with `MISMATCH`** if the file is not the one stamped. Always prints that a receipt does not show who made the file or that its content is true.
- `nancy ledger anchor PATH --method tsa|ots [--anchors DIR] [--proof FILE]` is the same two steps for the head.
- `nancy ledger verify PATH [--anchors DIR] [--ca-file CA]` now also checks anchors. With none found it passes as before and prints `no anchors found at DIR` and the old note that cutting entries off the end cannot be seen. With some, the note says what *can* be seen: any cut behind the latest anchor. *(Changed by [ADR-0016](ADR-0016-kek-rotation-and-handover-hardening.md), Patch 20: with `--anchors` or `--ca-file`, finding nothing to check is exit 1; with `--ca-file`, a time-stamp signature must be checked and the note names the latest checked anchor.)*

### What the file store does
Files Nancy creates are mode 0600 in directories of 0700. A write never overwrites (`create_new`); the one place that replaces a file does it atomically. A proof is read up to 1 MiB and no more. Anchor names are `<seq:010>-<method>-<proof hash, 12 characters>.<tsr|ots>`, so storing the same proof twice is a no-op and two proofs for the same head sit side by side.

### Periodic job
[`docs/guides/ledger-anchoring.md`](../guides/ledger-anchoring.md) has a script and a cron and systemd example. It runs `nancy ledger verify` first and **refuses to anchor a ledger that does not verify**, because a stamp on a bad head would make the damage look official.

## Consequences
- **The anchors folder is not protected by itself.** Whoever can rewrite the ledger and the folder can replace both with a consistent, shorter or different pair, and a bare `nancy ledger verify` will pass with only a note. What stops this is either (a) `--ca-file`, so that tokens must carry the real authority's signature, which the attacker cannot forge, or (b) a copy of the folder kept where the ledger's host cannot reach it (`--anchors`). The demo (`examples/anchor_demo.sh`) shows each case, including the one where deleting the folder hides a cut. This is stated in the guarantees page and the threat model rather than left to be found.
- **A receipt shows time of existence. It does not show truth, authorship or ownership.** Every output of `receipt verify` and every guide says so. The patch's pitfall list names the opposite claim as the thing to avoid, and the claims check ([`scripts/claims-lint.sh`](../../scripts/claims-lint.sh)) runs over the new docs.
- **A pending OpenTimestamps proof is not yet evidence of a time.** `nancy` reports it as *pending* and prints the `ots upgrade` step; the ledger verifier counts it as an anchor (it names the entry) but reports it separately, and it will not be listed as *anchored in Bitcoin* until it is.
- **OpenTimestamps proofs are checked for shape only.** A forged `.ots` file with a made-up block height reads as a Bitcoin attestation to Nancy. `ots verify` against a node is the only check, and the guides say that this is the step that counts.
- **A signed token is checked only when `--ca-file` is given.** Without it, a token with an altered year reads as the altered year (a test shows this, and shows `--ca-file` rejecting it).
- **Requires `openssl` on the machine for signature checks.** Without it the checks that need it say so and fail; they never pass silently. The openssl-backed tests skip if it is missing, and `NANCY_DEMO_STRICT=1` makes the demo fail rather than skip.
- **The first line of the statement is part of the format.** The statement's first line carries its version (`v1`), and each anchor record has a `v` field that the reader checks and rejects if unknown. A new format version means a new reader; old anchors keep their statement files, so they can be rebuilt and checked by hand.
- **New dependencies:** none. The DER reader and OpenTimestamps walker are in the crate; `sha2`, `serde_json` and `tempfile` were already there. `cargo deny` is unchanged.
- **Time shown is the authority's or Bitcoin's, to the second (TSA) or the block (OTS).** It is not the ledger's own `ts`, which stays self-asserted.
- Tests use real vectors made by `openssl ts` and by the reference OpenTimestamps library, stored as hex text so the patch stays plain text. The private key of the throwaway authority that made the TSA vectors was discarded; its certificates are in the vectors folder and are test data, not trust anchors.

## Not done
- **No Bitcoin verification, no Merkle proofs checked, no certificate-chain logic in Nancy.** Deliberate; see above.
- **No `ots upgrade` or calendar fetch inside Nancy.** The person runs `ots upgrade` and stores the new file; the old pending one stays alongside.
- **No built-in choice of authority.** The guide names FreeTSA as an example of a free one and says what is not known about it. Picking the authority for Kamanau's real ledger is a decision for them (open question 40).
- **No revocation or expiry checks beyond what `openssl ts -verify` does.** In particular, no policy on what to do when an authority's certificate expires after a token was issued (the usual answer, that a token made while the certificate was valid stays valid, is `openssl`'s behaviour, not Nancy's).
- **The guide has not been reviewed by a non-technical reader**, and the Spanish text has not been read by a native speaker. Two acceptance boxes stay open.
- **The legal question is asked, not answered.** See below.

## Open points
For Kamanau (also in `docs/open-questions-for-kamanau.md`, questions 39 to 42):
1. **Weight in a recurso de protección.** How would a court weigh a receipt under *sana crítica*, from an authority like FreeTSA, from a qualified commercial one, and from OpenTimestamps? (Extends question 10.)
2. **The pending time-stamping bill.** A Cámara de Diputados headline of 24 November 2026 says the Chamber approved a modernisation of the electronic-signature system; the page would not load, so nothing is known about its content, and the earlier note ties Bill 18286 to a time-stamping rule in Law 19.799. Does it change which kind of authority is worth using?
3. **Which authority**, if any, Kamanau would use for the ledger, and whether a paid or a qualified one is worth the cost.
4. **Who holds the off-site copy of the anchors**, and whether a second party (a lawyer, a partner organisation) should.

For the maintainer:
5. **Whether Nancy should make the HTTP request itself** in a separate, optional crate, outside the red lines. Not done here.
6. **Who reads the guide as a non-technical reader** (acceptance box 3) and who checks the Spanish.
7. **Whether to anchor on every release or on a timer**, and with which method (the guide suggests both, daily).

## Sources
- OpenTimestamps: [opentimestamps.org](https://opentimestamps.org) (calendars free, donation-funded) and the [client README](https://github.com/opentimestamps/opentimestamps-client) (verification needs a Bitcoin Core node; "production software"; `ots stamp` takes files; `ots verify -d DIGEST`).
- FreeTSA: [freetsa.org](https://freetsa.org) (endpoint, certificates, March 2026 certificate change, usage policy at freetsa.org/freetsa.html, not fully read).
- RFC 3161 (Time-Stamp Protocol) and the `openssl-ts` manual for `-query`, `-reply` and `-verify`.
- Chile: [`verified-facts.md`](../research/verified-facts.md) (Bill 18286; headline only, not read).
