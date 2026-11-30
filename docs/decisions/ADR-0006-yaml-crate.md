# ADR-0006: YAML crate for the taxonomy, and Rust 1.89 as the minimum version

- **Status:** accepted
- **Date:** 2026-11-30
- **Decided by:** maintainer (proposed during Patch 03)

## Context
Patch 03 reads the taxonomy from YAML. ADR-0005 left the YAML crate open and warned that `serde_yaml` is archived. The loader must reject unknown keys, duplicate keys and bad enum values loudly, with a line and column, and must not turn words such as `no` or `none` into booleans or nulls (ids like `none` exist in `consent_quality`).

## Options considered
Checked on 30 Nov 2026 against crates.io and the crates' own metadata.

| Crate | State | Notes |
|---|---|---|
| `serde_yaml` | Deprecated by its author (last release March 2024) | The original. Do not start new code on it. |
| `serde_yml` | Deprecated; its latest release is a shim that forwards to another crate | Avoid. |
| `serde_norway` | Fork of `serde_yaml`, last release December 2024 | Works, but low activity and it keeps the libyaml port with `unsafe` inside. |
| `serde_yaml_ng` | Fork, last release May 2024 | Same concern. |
| `serde-saphyr` | 2.2.0, released 18 Nov 2026 | Pure Rust, `MIT OR Apache-2.0`, panic-free parsing, reports line and column. Needs Rust 1.89. |

A probe with `serde-saphyr` confirmed: `deny_unknown_fields` errors carry a position; duplicate mapping keys are an error; an unknown enum variant is an error; `id: no` stays the string `no`.

## Decision
- Use `serde-saphyr` with `default-features = false, features = ["deserialize"]`. That leaves out serialization, comment capture and the `include` feature (which can read other files and is not wanted for untrusted-shaped input).
- Raise `rust-version` in `Cargo.toml` from 1.85 to **1.89** to match.
- Hand-write the small error type instead of adding `thiserror`; fewer dependencies to audit.
- `jsonschema` and `tempfile` are **dev-dependencies** only. They keep `taxonomy/schema/axis.schema.json` and the Rust validator in agreement, and (since Patch 05) check the generated incident schema against the public cases; they are not in the shipped binary.
- `serde_json` became a normal dependency in Patch 05, because the compiler writes the incident schema and the GlobaLeaks questionnaire as JSON. `jsonschema` stayed a dev-dependency: the compiler builds the schema, it does not validate with it.

## Consequences
- Anyone building from source needs Rust 1.89 or newer. `rustup` (the documented install path) gives that. The Ubuntu `apt` package `rustc` 1.75 is too old; this is already outside the quick start.
- The new runtime dependencies are all permissive (`MIT OR Apache-2.0`; `encoding_rs` is `(Apache-2.0 OR MIT) AND BSD-3-Clause`), compatible with ADR-0001. See `docs/research/third-party-licenses.md`.
- If `serde-saphyr` is abandoned, the YAML is plain enough that swapping the crate touches `src/taxonomy/loader.rs` only.
