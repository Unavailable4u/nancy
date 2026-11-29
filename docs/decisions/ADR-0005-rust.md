# ADR-0005: Rust for all Nancy code

- **Status:** accepted
- **Date:** 2026-11-30
- **Supersedes:** the language and tooling choices in ADR-0002

## Context
The starter was scaffolded in Python (ADR-0002). The maintainer chose to build the core in Rust from the start, before any real code existed, so no logic had to be ported. Reasons: memory safety for key material (Patch 07), a single static binary that outside auditors can run to verify a ledger without installing a runtime, and a type system that can make illegal case-lifecycle states unrepresentable (Patch 12).

## Decision
- Rust, stable channel, pinned to `stable` with `rustfmt` and `clippy` in `rust-toolchain.toml`. Minimum supported version is `rust-version` in `Cargo.toml`.
- One crate named `nancy` (library plus the `nancy` binary). Modules mirror the old package layout: `src/taxonomy/`, `src/ledger/`, `src/shred/`, `src/deletion/`, `src/lifecycle/`. Split into a workspace only when a second binary is needed.
- `clap` (derive) for the CLI. Tests: unit tests next to the code, end-to-end tests in `tests/` that run the compiled binary.
- Lint and format gates: `cargo fmt --check` and `cargo clippy -- -D warnings`. `unsafe_code` is forbidden crate-wide.
- `Cargo.lock` is committed and CI uses `--locked`, so every reviewer builds the same dependency versions.
- No home-made crypto. Use maintained, audited crates (see the map below).
- Open Terms Archive stays in Node.js in its own repositories. GlobaLeaks and Uwazi run as separate deployments, never vendored into this repo.

## Crate map (starting points; verify maintenance status when you add each one)
| Need | Python starter | Rust crate to evaluate |
|---|---|---|
| CLI | Typer | `clap` |
| Data structs and JSON | dataclasses, `json` | `serde`, `serde_json` |
| YAML (taxonomy) | PyYAML | a maintained serde YAML crate (`serde_yaml` is archived, so check alternatives) |
| JSON Schema | jsonschema | `jsonschema` |
| Hashing | `hashlib` | `sha2` |
| Authenticated encryption, key wrap | `cryptography` AESGCM | `aes-gcm`, `hkdf` or `argon2` |
| Signatures | `cryptography` Ed25519 | `ed25519-dalek` |
| Wiping key memory | not possible | `zeroize` |
| Errors | exceptions | `thiserror` (library), `anyhow` (binary) |
| File locking | `fcntl.flock` | `std::fs::File::lock` (Rust 1.89+, raise `rust-version` if used) or `fs4` |

## Consequences
Slower to write than Python and a steeper learning curve, which costs time before the LOI. In return, key handling and the verifier get stronger guarantees. The ledger file format, not the language, remains the contract (ADR-0003), so a later rewrite of any part stays possible.
