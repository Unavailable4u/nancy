# Patch index

| Patch | Title | Track |
|---|---|---|
| 00 | [Bootstrap](PATCH-00-bootstrap.md) | LOI |
| 01 | [Verification sprint](PATCH-01-verification-sprint.md) | LOI |
| 02 | [Threat model and data-protection design](PATCH-02-threat-model.md) | LOI |
| 03 | [Taxonomy v0](PATCH-03-taxonomy.md) | LOI |
| 04 | [Public case seed set](PATCH-04-public-cases.md) | LOI |
| 05 | [Taxonomy compiler](PATCH-05-compiler.md) | LOI |
| 06 | [Hash-chained ledger](PATCH-06-ledger.md) | LOI |
| 07 | [Crypto-shredding](PATCH-07-crypto-shred.md) | LOI |
| 08 | [Deletion-evidence protocol](PATCH-08-deletion-evidence.md) | LOI |
| 09 | [Terms collection](PATCH-09-terms-collection.md) | LOI |
| 10 | [LOI assembly](PATCH-10-loi.md) | LOI |
| 11 | [Crosswalks](PATCH-11-crosswalks.md) | Year |
| 12 | [Case lifecycle](PATCH-12-lifecycle.md) | Year |
| 13 | [Promotion gate](PATCH-13-promotion-gate.md) | Year |
| 14 | [Evidence receipts and anchoring](PATCH-14-evidence-receipts.md) | Year |
| 15 | [Clause tagging and scaling](PATCH-15-clause-tagging.md) | Year |
| 16 | [Claims-diff feed](PATCH-16-claims-diff.md) | Year |
| 17 | [Chile regime map](PATCH-17-regime-map.md) | Year |
| 18 | [Aggregates and gap reports](PATCH-18-aggregates.md) | Year |
| 19 | [OECD and ISO export](PATCH-19-export.md) | Year |
| 20 | [Review, release, handover](PATCH-20-handover.md) | Year |

Patch status: update this table as you merge (add a Status column when you start).

## Optional add-ons

Small hardening steps inside the patches above. Each has a time box and its own acceptance list, which does **not** block the patch. When you fall behind, cut add-ons first (see [`../04-schedule-to-LOI.md`](../04-schedule-to-LOI.md)).

| Add-on | In patch | What | Time box | Priority |
|---|---|---|---|---|
| A | 03 | Guardrail checks in CI: forbidden files, claims lint, dependency policy | 2 h | Do |
| B | 06 | Second, independent ledger verifier and shared test vectors | 3 h | Do |
| C | 06, 07, 18 | Property-based tests | 2 h, 1 h, 1 h | If time |
| D | 06, 07, 08 | One-command demo that CI runs | 1 h, then 15 min each | Do |
| E | 08 | Deletion coverage report | 3 h | If time |
| F | 10 | README limits and a Spanish summary | 1 h | Do |

The schedule has no slack. The "Do" add-ons (A, B, D, F) add about one working day in total: do A with Patch 03, B and D with Patch 06, F on Dec 14. Drop them as soon as you are half a day behind.
