# ADR-0001: Licensing

- **Status:** accepted
- **Date:** 2026-11-30

## Context

Nancy sits next to AGPL-3.0 software (GlobaLeaks) and reuses MIT software (Uwazi) and the Open Terms Archive engine, whose own licence you must read before copying code. Mozilla's form asks how you will work in the open. Taxonomy and docs are content, not code.

## Options

1. **Code AGPL-3.0-or-later; taxonomy and docs CC BY 4.0.** Keeps network-use changes open, matches the ecosystem, and CC BY matches the OECD licence you adapt from.
2. **Code Apache-2.0 or MIT; content CC BY 4.0.** Easier for others to embed, including closed products.
3. **Dual or custom.** Not recommended for a first release.

## Recommendation

Option 1, unless Kamanau or Mozilla's host terms require otherwise. A tool near sensitive cases benefits from forks staying open. Check that nothing you copy has an incompatible licence (for example, read the Open Terms Archive engine licence before reusing any of its code; using the engine unmodified as a tool is different from copying it).

## Decision

Option 1 (accepted 2026-11-30):

- **Code** (everything under `src/`, `tests/`, `scripts/`): `AGPL-3.0-or-later`. See `LICENSE`.
- **Content** (taxonomy, terms collection, case records, docs): `CC-BY-4.0`. See `LICENSE-CONTENT`.
- Every `.rs` file carries `// SPDX-License-Identifier: AGPL-3.0-or-later`; `Cargo.toml` sets `license = "AGPL-3.0-or-later"`.
- Reconsider only if Kamanau or Mozilla's host terms require otherwise. Do not copy third-party code (GlobaLeaks, Open Terms Archive engine) without checking its licence against this decision first.

## Consequences

Add `LICENSE` (code) and `LICENSE-CONTENT` (taxonomy, docs). Add SPDX headers to new source files. Record third-party licences in `docs/research/third-party-licenses.md` when you add dependencies.
