# ADR-0002: Language and tooling

- **Status:** superseded by [ADR-0005](ADR-0005-rust.md) (language and tooling only; the other decisions below still stand)
- **Date:** 2026-11-30

## Context
You work on Ubuntu, with a short runway to the LOI, a security-sensitive scope and a need for reviewers to reproduce results.

## Decision
- Python 3.11+ for all Nancy code (Ubuntu 24.04 ships 3.12).
- Typer for the CLI; pytest for tests; ruff for lint and format.
- `cryptography` for all primitives. No home-made crypto.
- PyYAML and jsonschema for taxonomy and schemas.
- Open Terms Archive stays in Node.js in its own repositories.
- GlobaLeaks and Uwazi run as separate deployments, never vendored into this repo.

## Consequences
One language to learn for the core. Everything runs offline. Revisit if the ledger needs a faster implementation later; the file format, not the language, is the contract.
