# Architecture

## Components

```
 Reporter ──► GlobaLeaks (confidential intake, separate deployment)
                  │  human recipient reviews report
                  ▼
        Promotion gate (Patch 13)  ── produces a de-identified record
                  │
                  ▼
   ┌────────────── Nancy ───────────────────────────────────────┐
   │  Taxonomy ──► compiler ──► questionnaire / Uwazi CSV / schema│
   │  Case ledger (hash chain, commitments only)                  │
   │  Key store (per-record keys, enables crypto-shredding)       │
   │  Deletion-evidence protocol (orders, attestations, clock)    │
   └──────────────────────────────────────────────────────────────┘
                  ▲
   Public data ───┘  Terms collection (Open Terms Archive),
                     public cases, regulatory map ──► gap reports
```

## Trust boundaries

1. **Reporter to GlobaLeaks.** Owned by the intake tool. Nancy never sees identities or raw reports.
2. **GlobaLeaks to Nancy.** Only through a human who chooses to promote a de-identified record. No automatic export.
3. **Nancy to the public.** Only aggregates above thresholds, public-source data, and consented case studies.

## Data classes

| Class | Examples | Where it may live |
|---|---|---|
| Public | Court records, company terms, laws, taxonomy | This repo, public data repos |
| Synthetic | Fake cases for tests and demos | `data/synthetic/` |
| Confidential | Reports, identities, evidence files | **Never in this repo.** Only in the intake tool or the owner's own storage |
| Key material | KEKs, per-record keys, signing keys | Key store outside git, restricted permissions |

## Design rules

- Store commitments, not content. The ledger holds salted hashes and event metadata.
- Store less. Identifiability is judged at processing time, so anything stored may become identifying later.
- Everything must run offline and on synthetic data, so reviewers can reproduce it.
- Every claim of integrity must come with a way to check it (a verifier).

## Language and tools

Rust (stable, installed with rustup), `clap` CLI, `cargo test`, `rustfmt` and `clippy`, RustCrypto crates for primitives, `serde` for data, and a JSON Schema crate for schemas. See ADR-0005. Open Terms Archive runs on Node.js in its own repos. Record changes to these choices as ADRs in `docs/decisions/`.
