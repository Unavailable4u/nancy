# Nancy

Open tooling for following mental and biometric privacy cases from first report to verified remedy.

**Status:** pre-alpha. Planning docs and the build guide live in [`docs/`](docs/00-START-HERE.md).

## What this repo contains (planned)

| Area | Folder | Built in |
|---|---|---|
| Incident taxonomy (Spanish and English) | `taxonomy/` | Patch 03 |
| Public case seed set | `cases/public/` | Patch 04 |
| Taxonomy compiler and schemas | `src/nancy/taxonomy`, `schemas/` | Patch 05 |
| Tamper-evident case ledger | `src/nancy/ledger` | Patch 06 |
| Crypto-shredding | `src/nancy/shred` | Patch 07 |
| Deletion-evidence protocol | `src/nancy/deletion` | Patch 08 |
| Neurotech and biometric terms collection | `terms/` | Patch 09 |

## Ground rules

1. **No real reporter data in this repo, ever.** Only synthetic data or public records with a cited source.
2. Nancy does not replace a confidential intake tool. Intake is configured in GlobaLeaks; Nancy adds the taxonomy, integrity and remedy layers.
3. Nothing here is legal advice. Legal content comes from Kamanau's lawyers.

## Quick start (Ubuntu)

```bash
make setup
source .venv/bin/activate
make check
nancy doctor
```

## License

Not chosen yet. Decide in [ADR-0001](docs/decisions/ADR-0001-licensing.md) during Patch 00, then add a `LICENSE` file.
