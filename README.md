# Nancy

Open tooling for following mental and biometric privacy cases from first report to verified remedy.

**Status:** pre-alpha. Planning docs and the build guide live in [`docs/`](docs/00-START-HERE.md).

## What this repo contains (planned)

| Area | Folder | Built in |
|---|---|---|
| Incident taxonomy (Spanish and English) and its validator | [`taxonomy/`](taxonomy/v0/CHANGELOG.md) | Patch 03 |
| Public case seed set, case schema and validator | [`cases/public/`](cases/public/README.md), `schemas/`, `src/cases/` | Patch 04 |
| Taxonomy compiler: incident schema, docs, Uwazi CSVs, GlobaLeaks questionnaire | [`src/taxonomy/build.rs`](src/taxonomy/build.rs), [`tests/golden/`](tests/golden/) | Patch 05 |
| Tamper-evident case ledger, its verifier and demo | [`src/ledger/`](src/ledger/mod.rs), [`docs/security/ledger-guarantees.md`](docs/security/ledger-guarantees.md), [`examples/`](examples/ledger_demo.sh) | Patch 06 |
| Crypto-shredding: per-record keys, key store, payload store, demo | [`src/shred/`](src/shred/mod.rs), [`docs/security/shredding-limits.md`](docs/security/shredding-limits.md), [`examples/shred_demo.sh`](examples/shred_demo.sh) | Patch 07 |
| Deletion-evidence protocol | `src/deletion/` | Patch 08 |
| Neurotech and biometric terms collection | `terms/` | Patch 09 |
| Threat model, data-protection design, red lines | [`docs/security/`](docs/security/README.md) | Patch 02 |

## Ground rules

1. **No real reporter data in this repo, ever.** Only synthetic data or public records with a cited source.
2. Nancy does not replace a confidential intake tool. Intake is configured in GlobaLeaks; Nancy adds the taxonomy, integrity and remedy layers.
3. Nothing here is legal advice. Legal content comes from Kamanau's lawyers.

## Quick start (Ubuntu)

```bash
# one-time: a C linker, then Rust via rustup (https://rustup.rs)
sudo apt install -y build-essential curl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh   # then restart the shell

make setup
make check
cargo run -- doctor          # or: cargo install --path . && nancy doctor
cargo run -- taxonomy validate   # checks taxonomy/v0; exit code 1 and a list of problems on failure
cargo run -- cases validate      # checks cases/public against the taxonomy and the case rules
cargo run -- cases summary       # counts by axis value across the cases
cargo run -- taxonomy build      # writes build/: incident schema, docs, Uwazi CSVs, GlobaLeaks questionnaire
bash examples/ledger_demo.sh     # builds a synthetic ledger, verifies it, tampers with it, shows verification failing
```

Ledger commands (ledger files stay out of git; the demo writes to a temporary directory):

```bash
nancy ledger init case.ledger.jsonl
nancy ledger append case.ledger.jsonl --case-id "$(nancy ledger new-case-id)" --event reported --role recipient --commitment <64 hex>
nancy ledger verify case.ledger.jsonl   # exit 0, or exit 1 naming the first bad entry
nancy ledger head case.ledger.jsonl     # seq and entry_hash: publish or anchor this
```

To check a Nancy ledger without trusting our code: `python3 scripts/verify_ledger.py FILE`. The ledger is tamper-evident, not tamper-proof: cutting entries off the end is not detected unless you kept the head. See [what the ledger does and does not prove](docs/security/ledger-guarantees.md).

Building needs Rust 1.89 or newer (see [ADR-0006](docs/decisions/ADR-0006-yaml-crate.md)); `rustup` installs it.

## License

See [ADR-0001](docs/decisions/ADR-0001-licensing.md).

- Code: [AGPL-3.0-or-later](LICENSE)
- Taxonomy, terms collection and docs: [CC BY 4.0](LICENSE-CONTENT)
- Dependency licences: [`docs/research/third-party-licenses.md`](docs/research/third-party-licenses.md)
