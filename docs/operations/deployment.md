# Deployment

Part of the [operations manual](README.md). Read [Before any real data](README.md#before-any-real-data) first: today this describes a deployment with **synthetic data only**.

## What is deployed
Nancy is one command-line program. It runs no service, listens on no port and contains no network code. What leaves the host leaves because a person or a script you wrote sends it (for anchoring, a hash of a three-line statement).

**Not deployed by Nancy:** the intake tool. Confidential reports go to [GlobaLeaks](https://github.com/globaleaks/globaleaks-whistleblowing-software), installed and run by following its own documentation, on a **different host**. The files in [`deploy/globaleaks/`](../../deploy/globaleaks/README.md) are synthetic and were never loaded into a running instance.

## The host
- A dedicated Ubuntu machine or virtual machine. Not a developer's laptop, and not the intake host.
- Full-disk encryption. Encrypted swap or none; core dumps off; no hibernation.
- A filesystem without automatic snapshots, or with snapshots whose lifetime you control: a snapshot keeps shredded keys ([limits](../security/shredding-limits.md#overwriting-is-best-effort)).
- No cloud sync folder and no backup agent that picks up the data directories by itself.
- A dedicated user, `nancy`, with no shared password. Administrators of the host can read everything that is not shredded if they can also reach the KEK; name them in the role register.
- A clock that is kept right (time synchronisation). Nancy refuses to append when the clock is behind the last entry.

Needed: `git`, a C linker (`build-essential`), `curl`, Rust 1.89 or newer through [rustup](https://rustup.rs), `openssl` (time-stamp signatures), `python3` (the second ledger verifier). Optional: the `ots` client for OpenTimestamps.

## Install
```bash
sudo apt install -y build-essential curl git openssl python3
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh     # then open a new shell
git clone https://github.com/Unavailable4u/nancy.git
cd nancy
git checkout v0.1.0        # the release tag; until it exists, a commit you name in the operations log
make setup
make demo                  # must end with a PASS line
cargo build --locked --release
sudo install -m 0755 target/release/nancy /usr/local/bin/nancy
sudo mkdir -p /opt/nancy && sudo cp -r taxonomy examples scripts /opt/nancy/
sudo useradd --system --create-home --shell /bin/bash nancy
sudo install -d -o nancy -g nancy -m 700 /srv/nancy
nancy version
```
Check the commit or tag against what the release page or the person handing over gave you (`git rev-parse HEAD`). Commands that read the taxonomy look for `taxonomy/v0` under the current directory: run them from `/opt/nancy`, or pass `--taxonomy /opt/nancy/taxonomy/v0`.

## Layout

| What | Example path | Mode | Notes |
|---|---|---|---|
| Ledger | `/srv/nancy/ledger/case.ledger.jsonl` | 0600 | Confidential (metadata) |
| Anchors | `/srv/nancy/ledger/case.ledger.jsonl.anchors/` | 0700 | Beside the ledger; keep a copy elsewhere |
| Key store | `/srv/nancy/keys/keystore/` | 0700 | Short-lived backups only |
| Payload store | `/srv/nancy/data/payloads/` | 0700 | Ciphertext |
| KEK | `/media/nancy-kek/nancy.kek` | 0600 | A separate removable medium, plugged in only while a custodian works. Never inside a store, never in a backup of one |
| Authority certificate | `/srv/nancy/authority-ca.pem` | 0644 | Public |

Nancy refuses a KEK that other users can read, and a KEK inside the key store or payload store. It cannot see whether your backup tool collects the KEK from somewhere else: check that yourself.

## First setup
As the `nancy` user, with the KEK medium mounted:
```bash
umask 077
mkdir -p /srv/nancy/ledger /srv/nancy/keys /srv/nancy/data
nancy ledger init /srv/nancy/ledger/case.ledger.jsonl
nancy shred init --keystore /srv/nancy/keys/keystore \
  --payloads /srv/nancy/data/payloads --kek /media/nancy-kek/nancy.kek
nancy ledger verify /srv/nancy/ledger/case.ledger.jsonl
nancy ledger head /srv/nancy/ledger/case.ledger.jsonl     # write this in the operations log
```
Then, before anything else: make the [escrow copy](key-management.md#the-escrow-copy), take the first [backup](backups-and-restore.md), and set up the [anchoring job](../guides/ledger-anchoring.md#the-periodic-job).

## Routine

| How often (proposal) | Task | Role |
|---|---|---|
| Daily | Anchoring job; someone reads a failure | `system`, maintainer |
| Daily | Backups of ledger, anchors and payloads | maintainer |
| Daily | Backup of the key store; [purge](backups-and-restore.md#purging-key-store-backups) of old ones | custodian |
| Weekly | `nancy ledger verify` with `--anchors` pointing at the off-site copy; `nancy lifecycle status`; `nancy lifecycle drift` | maintainer |
| Monthly | `nancy promote audit`; read every override | custodian |
| Quarterly | [Restore drill](backups-and-restore.md#restore-drill); [escrow check](key-management.md#the-escrow-copy); review the role register | both custodians, maintainer |
| Yearly | [Rotate the KEK](key-management.md#rotating-the-kek); review this manual and the threat model | custodians, maintainer, lawyer |
| At each release | Promotion overrides read; [small-count re-check](../security/data-protection-design.md#4-small-count-and-rare-case-rules) (RC-6) | custodian, maintainer |

## Updating
1. Read the changes between your commit and the new tag, above all any new ADR and any change to `docs/security/`.
2. In a fresh checkout: `make setup && make demo`. If you maintain the code too, `make check` (needs `cargo install cargo-deny --locked`).
3. Back up. Run the **new** binary's `nancy ledger verify` against a **copy** of your ledger.
4. Install. Keep the previous binary until the new one has done a day's routine.
5. Write the commit and `nancy version` in the operations log.

A behaviour change to know about when updating from before 0.1.0: `nancy ledger verify` with `--ca-file` or `--anchors` now exits 1 when it finds nothing to check ([ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md)).
