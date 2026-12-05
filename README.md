# Nancy

Nancy is open tooling for following mental and biometric privacy cases from first report to a recorded remedy, with a tamper-evident record of what was ordered, claimed and checked.

**Status:** pre-alpha, built on synthetic data and public records only. Read what it does not do [below](#what-nancy-does-not-do) and the [threat model](docs/security/threat-model.md) before relying on any part of it. The build guide lives in [`docs/`](docs/00-START-HERE.md).

## Status at a glance

Everything here runs on **synthetic data and public records**. There is no deployment, no user and no real report, and Nancy is **not ready for real reports**. Built does not mean reviewed: almost nothing below has had an outside reader yet. The full part-by-part account, with what each part waits on and a proposed fellowship plan, is in [`docs/STATUS.md`](docs/STATUS.md).

| Stage | Count | What it covers |
|---|---|---|
| **Done**: built, tested, in `make demo` or CI | 7 | Facts register; taxonomy validator and compiler; case schema and validator; hash-chained ledger with two independent verifiers; crypto-shredding; repository guardrails; one-command demo |
| **Partly done**: built, but waiting on a named person before real use or publication | 13 | Taxonomy content and public cases (Spanish and source checks pending); threat model; crosswalks; case lifecycle; promotion gate; evidence receipts; clause tagging; claims-diff feed; Chile regime map (0 of 27 rows lawyer-reviewed); aggregates (*k* is a placeholder); OECD export (blank sheets); operations and handover drafts |
| **Not started**: a design or guide only | 9 | **Deletion-evidence protocol** (Patch 08); **terms collection** (Patch 09); ISO/IEC 25870 mapping; reporter withdrawal token; a running intake instance; independent security review; host agreement and training; a release with a DOI; any real intake |
| **Planned for the fellowship** | 18 items in 4 quarters | A proposal, to be revised with the host organisation: [`docs/STATUS.md`, section 5](docs/STATUS.md#5-fellowship-plan-proposed) |

The two parts not started are the ones the project exists for: recording whether a deletion order was carried out and who checked (Patch 08), and tracking companies' data terms over time (Patch 09). They open the fellowship plan.

## Quick start (Ubuntu)

One-time: a C linker, `git` and `openssl`, then Rust 1.89 or newer through [rustup](https://rustup.rs) (restart the shell afterwards).

```bash
sudo apt install -y build-essential curl git openssl
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
```

Get the code:

```bash
git clone https://github.com/Unavailable4u/nancy.git
cd nancy
```

Then three commands:

```bash
make setup                      # Rust components and dependencies
make demo                       # builds, then runs every synthetic check and demo (about a minute the first time)
cargo run -- cases summary      # counts across the public case seed set
```

`make demo` writes nothing to the repository and ends with a `PASS:` line, or exits non-zero at the first step that misbehaves. Real output:

```text
Nancy demo: synthetic data and public records only; nothing is written to the repository.

[1/12] taxonomy validate    PASS     10 axes, 66 terms, no problems found; Spanish review: 66 pending, 0 done
[2/12] cases validate       PASS     3 cases: no problems found; 10 notes
[3/12] cases summary        PASS     3 cases (2 with limited public information), 7 source entries
[4/12] taxonomy build       PASS     16 files; a second build is byte-identical
[5/12] ledger demo          PASS     changed, deleted and reordered entries detected; truncation needs the anchored head
[6/12] shred demo           PASS     shredded record unreadable, ledger still verifies (not legal deletion)
[7/12] deletion evidence    SKIPPED  'nancy deletion' not found (Patch 08 not merged)
[8/12] lifecycle demo       PASS     illegal steps refused, drift detected, entries that skip the state machine caught
[9/12] promotion demo       PASS     risky records blocked without an override and a second approver, refusals write nothing
[10/12] receipt and anchor  PASS     receipt fits only its file; entries cut off or rewritten behind an anchor are found
[11/12] regime map           PASS     reviewed by a lawyer: 0 of 27 rows (instruments 0/8, events 0/9, coverage 0/10); the draft is marked, the published file holds no unreviewed row
[12/12] aggregates           PASS     no published cell below k, a second run is byte-identical, a release that undoes an earlier one is refused (k is a placeholder: draft)

PASS: 11 of 12 steps ran, 1 skipped (listed above), in 25s (budget 120s)
```

Add `NANCY_DEMO_VERBOSE=1` to see every step's full output. Step 7 is skipped until the deletion-evidence protocol (Patch 08) is merged; `NANCY_DEMO_STRICT=1` turns a skipped step into a failure. Numbers and the commands that produce them: [`docs/loi/evidence.md`](docs/loi/evidence.md).

## What exists now, and what is planned

This is the detailed table. The summary above and [`docs/STATUS.md`](docs/STATUS.md) group the same rows as done, partly done and not started.

| Area | Where | Status |
|---|---|---|
| Threat model, data-protection design, red lines | [`docs/security/`](docs/security/README.md) | Drafted (Patch 02). No external review yet ([review log](docs/security/review-log.md)) |
| Security review, operations and handover: operations manual (deployment, keys, backups, incidents, destruction), disclosure policy, user guides in English and Spanish, KEK rotation, release bundle, handover plan | [`docs/operations/`](docs/operations/README.md), [`SECURITY.md`](SECURITY.md), [guides](docs/guides/users/README.md), [release](docs/release.md), [handover](docs/handover.md), [ADR-0016](docs/decisions/ADR-0016-kek-rotation-and-handover-hardening.md) | Draft (Patch 20). **The independent review is not commissioned; no host staff have run anything; no release is tagged or archived and there is no DOI; private vulnerability reporting still has to be confirmed and tested.** An AI-assisted [pre-review](docs/security/pre-review-2026-12-05.md) fixed five findings; it is not a review. The Spanish has had no native reader |
| Incident taxonomy, English and Spanish, with a validator | [`taxonomy/`](taxonomy/v0/CHANGELOG.md) | Exists (Patch 03): draft v0.1.0. Spanish text awaits a native reviewer |
| Public case seed set, case schema and validator | [`cases/public/`](cases/public/README.md), `schemas/`, `src/cases/` | Exists (Patch 04): three cases coded from public sources |
| Taxonomy compiler: incident schema, docs, Uwazi CSVs, GlobaLeaks questionnaire | [`src/taxonomy/build.rs`](src/taxonomy/build.rs), [`tests/golden/`](tests/golden/) | Exists (Patch 05) |
| Tamper-evident case ledger, its verifier and a second, independent verifier | [`src/ledger/`](src/ledger/mod.rs), [`scripts/verify_ledger.py`](scripts/verify_ledger.py), [guarantees](docs/security/ledger-guarantees.md) | Exists (Patch 06) |
| Crypto-shredding: per-record keys, key store, payload store | [`src/shred/`](src/shred/mod.rs), [limits](docs/security/shredding-limits.md) | Exists (Patch 07) |
| Case lifecycle: state machine, a ledger event for every step, drift report against the intake tool's status counts | [`src/lifecycle/`](src/lifecycle/mod.rs), [`deploy/globaleaks/`](deploy/globaleaks/README.md), [ADR-0008](docs/decisions/ADR-0008-case-lifecycle.md) | Draft (Patch 12). The lifecycle awaits Kamanau's sign-off; the GlobaLeaks files are synthetic and were not loaded into a running instance |
| Promotion gate: a form with no free text, a re-identification risk checklist, a recorded override and second approver for blocked records, an audit that finds promotions written around it | [`src/promotion/`](src/promotion/mod.rs), [ADR-0009](docs/decisions/ADR-0009-promotion-gate.md) | Draft (Patch 13). The severity table, *k* and the quasi-identifiers are placeholders awaiting Kamanau; roles are labels, so a second person is recorded, not proven; **no external security review yet, so not for real reports** |
| Evidence receipts (a file's hash, time-stamped by an outside party) and ledger anchoring (catches entries cut off the end behind an anchored head) | [`src/receipt/`](src/receipt/mod.rs), [ADR-0010](docs/decisions/ADR-0010-evidence-receipts-and-anchoring.md), [receipts guide (EN/ES)](docs/guides/evidence-receipts.md), [anchoring guide](docs/guides/ledger-anchoring.md), [`examples/anchor_job.sh`](examples/anchor_job.sh) | Draft (Patch 14). Nancy sends nothing: a person or a job does the sending. Time-stamp signatures are checked through `openssl` only with `--ca-file`; OpenTimestamps proofs are read, not checked against Bitcoin. The guide has had no non-technical reader, the Spanish no native reader, and the legal question is open |
| Clause tagging: a person runs a model, Nancy checks each quoted passage, a person decides every tag, and a tag stops applying when the policy text changes | [`src/tagging/`](src/tagging/mod.rs), [ADR-0011](docs/decisions/ADR-0011-clause-tagging.md), [guide](docs/guides/clause-tagging.md), [evaluation](docs/tagging-evaluation.md) | Draft (Patch 15). Tooling only: no gold set, no accuracy numbers, no native review of the Spanish definitions, and no products added to the collection yet. Nancy calls no model |
| Claims-diff feed: tagged passages that changed between versions, classified and summarised by a person, as English and Spanish Atom feeds and a static site with a correction policy | [`src/claims/`](src/claims/mod.rs), [ADR-0012](docs/decisions/ADR-0012-claims-diff-feed.md), [guide](docs/guides/claims-diff.md), [correction policy](docs/claims/correction-policy.en.md), [`examples/claims_demo.sh`](examples/claims_demo.sh) | Draft (Patch 16). Tooling only: no real entry exists, nothing is hosted, and the Spanish has had no native reader |
| Chile regime map: a dated, sourced map of which Chilean rules may cover which incidents, where the answer is unclear, and the switch to the new data law on 15 Oct 2027; published only after lawyers review each row | [`regime/`](regime/instruments.yaml), [`src/regime/`](src/regime/mod.rs), [ADR-0013](docs/decisions/ADR-0013-regime-map.md), [guide](docs/guides/regime-map.md) | Draft (Patch 17). **No lawyer has reviewed any row, so nothing is published.** The neurorights bill's status is not verified on the Chamber's site, several primary texts were not read, and the Spanish has had no native reader. Not legal advice |
| Aggregates: counts per taxonomy term with every small cell, and every cell that would give one away by subtraction, withheld; a check that refuses a second release that would undo the first; a report template in English and Spanish | [`src/aggregate/`](src/aggregate/mod.rs), [ADR-0014](docs/decisions/ADR-0014-aggregates.md), [guide](docs/guides/aggregates.md), [threat review](docs/security/aggregate-threats.md) | Draft (Patch 18). ***k* is a placeholder awaiting Kamanau, so every release and report is a DRAFT. No outside reader has tried to re-identify a record.** The searches behind the suppression cover small tables only; with few records almost nothing is published; the Spanish has had no native reader |
| Crosswalks to the OECD framework, Science policy columns and Externado instruments, with an id check | [`docs/crosswalks.md`](docs/crosswalks.md), [gaps](docs/crosswalk-gaps.md) | Draft (Patch 11), unreviewed. The OECD list still needs checking against the paper. ISO/IEC 25870: nothing mapped, unpublished |
| OECD export of public cases: a person writes what the record lacks, a person approves each record in a ledger, a missing mandatory value blocks | [`src/export/`](src/export/mod.rs), [`export/oecd/`](export/oecd/mapping.yaml), [ADR-0015](docs/decisions/ADR-0015-export.md), [guide](docs/guides/export.md) | Draft (Patch 19). **The shipped sheets are blank, so no real case exports yet.** The field list is from a secondary source; no submission route is confirmed and nobody has been contacted ([log](docs/export-contacts.md)). No ISO/IEC 25870 export: unpublished |
| Deletion-evidence protocol | `src/deletion/` | **Not started** (Patch 08), moved to the fellowship plan, quarter 1: [guide](docs/patches/PATCH-08-deletion-evidence.md); no code yet; about 1.5 days planned |
| Neurotech and biometric terms collection | `terms/` | **Not started** (Patch 09), moved to the fellowship plan, quarter 1: [guide](docs/patches/PATCH-09-terms-collection.md); nothing collected yet; about 1.5 days planned |
| One-command demo and evidence file | [`examples/demo_all.sh`](examples/demo_all.sh), [`docs/loi/`](docs/loi/evidence.md) | Done (Patch 10). Every number in the evidence file has its command; one demo step is skipped until Patch 08 |

The patch list is in [`docs/patches/INDEX.md`](docs/patches/INDEX.md), with a status for each patch.

## What Nancy does not do

- It does not take reports. Confidential intake is GlobaLeaks; Nancy never sees identities or raw reports ([architecture](docs/02-architecture.md)).
- It does not prove that data was deleted. An attestation is a company's statement, never a verification ([red line 7](docs/security/red-lines.md#7-claim-that-deletion-is-proven-when-only-an-attestation-was-received); the protocol itself is Patch 08, not built).
- It does not make a small dataset anonymous ([data-protection design, section 7](docs/security/data-protection-design.md#7-what-this-design-does-not-do)).
- The ledger detects tampering, but not entries cut off the end unless someone kept the head ([ledger guarantees](docs/security/ledger-guarantees.md#what-it-does-not-show)).
- Crypto-shredding is not claimed to be legal deletion; that is a question for lawyers ([shredding limits](docs/security/shredding-limits.md#it-is-not-legal-deletion), [open question 7](docs/open-questions-for-kamanau.md)).
- It has not been reviewed: **there has been no independent security review** ([brief](docs/security/independent-review.md)), no outside person has read the security documents ([review log](docs/security/review-log.md)), and the Spanish text awaits a native reader ([taxonomy changelog](taxonomy/v0/CHANGELOG.md)). It is not ready for real reports ([what must happen first](docs/operations/README.md#before-any-real-data)).
- There is no real reporter data in this repo, and there must never be ([red line 6](docs/security/red-lines.md#6-include-real-personal-data-in-the-repo-ci-demos-screenshots-or-issue-reports)).
- Nothing here is legal advice. Legal content comes from Kamanau's lawyers ([working agreements](docs/03-working-agreements.md#legal-boundaries)).

## Ground rules

1. **No real reporter data in this repo, ever.** Only synthetic data or public records with a cited source.
2. Nancy does not replace a confidential intake tool. Intake is configured in GlobaLeaks; Nancy adds the taxonomy, integrity and remedy layers.
3. Nothing here is legal advice. Legal content comes from Kamanau's lawyers.

## More commands

```bash
make check                       # fmt, clippy, tests and the guard checks (needs cargo-deny: cargo install cargo-deny --locked)
cargo run -- doctor              # or: cargo install --path . && nancy doctor
cargo run -- taxonomy validate   # checks taxonomy/v0; exit code 1 and a list of problems on failure
cargo run -- cases validate      # checks cases/public against the taxonomy and the case rules
cargo run -- taxonomy build      # writes build/: incident schema, docs, Uwazi CSVs, GlobaLeaks questionnaire
cargo run -- taxonomy crosswalk-check  # checks the ids in taxonomy/v0/crosswalk against the taxonomy and local target lists
bash examples/ledger_demo.sh     # builds a synthetic ledger, verifies it, tampers with it, shows verification failing
bash examples/shred_demo.sh      # five synthetic records, shred one, show the ledger still verifies and the record is unreadable
bash examples/claims_demo.sh     # an invented policy changes; review, publish and correct the claims feed
cargo run -- regime validate     # checks regime/: ids, sources, dates, review records, wording
cargo run -- regime build        # reviewed rows only (none yet); add --include-unreviewed for a marked DRAFT
bash examples/aggregate_demo.sh   # synthetic: a small dataset publishes nothing, a larger one no cell below k, a risky second release is refused
cargo run -- aggregate build LEDGER --keystore KS --payloads PL --kek KEK   # counts with small cells hidden; a DRAFT while k is a placeholder
cargo run -- aggregate check OLD.json NEW.json   # refuse a pair of releases that would reveal a hidden cell
cargo run -- aggregate report RELEASE.json       # the report, English and Spanish, marked DRAFT
cargo run -- export check        # public cases against the OECD field list; exit 1 while sheets are blank
cargo run -- shred rotate-kek LEDGER --keystore KS --payloads PL --kek KEK --new-keystore KS2 --new-kek KEK2   # new master key; destroys nothing
bash scripts/make-release.sh     # release files in dist/ from a clean checkout; publishes nothing (docs/release.md)
```

Ledger commands (ledger files stay out of git; the demo writes to a temporary directory):

```bash
nancy ledger init case.ledger.jsonl
nancy ledger append case.ledger.jsonl --case-id "$(nancy ledger new-case-id)" --event reported --role recipient --commitment <64 hex>
nancy ledger verify case.ledger.jsonl   # exit 0, or exit 1 naming the first bad entry
nancy ledger head case.ledger.jsonl     # seq and entry_hash: publish or anchor this
nancy ledger anchor case.ledger.jsonl --method tsa   # step 1 of 2: writes what to get time-stamped; Nancy sends nothing
nancy ledger anchor case.ledger.jsonl --method tsa --proof answer.tsr   # step 2: stores the authority's answer
nancy ledger verify case.ledger.jsonl --ca-file authority-ca.pem   # chain, anchors and token signatures; fails if no signature could be checked
```

To check a Nancy ledger without trusting our code: `python3 scripts/verify_ledger.py FILE` (it checks the chain only, not anchors). The ledger is tamper-evident, not tamper-proof: cutting entries off the end is not detected unless the head was anchored or you kept it. With anchors (Patch 14, [guide](docs/guides/ledger-anchoring.md)) `nancy ledger verify` sees any cut behind the latest anchor, provided the anchors themselves were not replaced; keep a copy elsewhere. See [what the ledger does and does not prove](docs/security/ledger-guarantees.md).

Evidence receipts (Patch 14). The file never leaves your machine; only its hash does, and Nancy itself sends nothing:

```bash
nancy receipt hash photo.jpg                                   # SHA-256, read in pieces; nothing stored
nancy receipt stamp <hash> --method tsa                        # writes a request and says how to send it
nancy receipt stamp <hash> --method tsa --response answer.tsr --out photo.receipt.tsr
nancy receipt verify photo.receipt.tsr photo.jpg               # MATCH, or MISMATCH and exit 1
```

A receipt shows that a file existed by a time. It does not show that the file is true, who made it, or that a court will accept it. [Plain-language guide, English and Spanish](docs/guides/evidence-receipts.md).

Building needs Rust 1.89 or newer (see [ADR-0006](docs/decisions/ADR-0006-yaml-crate.md)); `rustup` installs it.

## License

See [ADR-0001](docs/decisions/ADR-0001-licensing.md).

- Code: [AGPL-3.0-or-later](LICENSE)
- Taxonomy, terms collection and docs: [CC BY 4.0](LICENSE-CONTENT)
- Dependency licences: [`docs/research/third-party-licenses.md`](docs/research/third-party-licenses.md)
- How to cite: [`CITATION.cff`](CITATION.cff)
- Reporting a vulnerability: [`SECURITY.md`](SECURITY.md)

## Resumen en español (traducción automática; pendiente de revisión por una persona hablante nativa)

Nancy es una herramienta abierta para seguir casos de privacidad mental y biométrica, desde el primer aviso hasta un resultado registrado.
Incluye una taxonomía de incidentes en español e inglés, tres casos públicos codificados y un registro que muestra si alguien lo alteró.
Estado: prototipo inicial. Solo usa datos sintéticos o registros públicos.
Límites: no recibe reportes, no demuestra que unos datos se hayan borrado y no da consejo legal.
El registro no detecta que le quiten entradas del final si nadie guardó su última referencia.
No ha habido revisión de seguridad independiente y todavía no sirve para denuncias reales. [Guías por grupo de personas usuarias](docs/guides/users/README.md).
