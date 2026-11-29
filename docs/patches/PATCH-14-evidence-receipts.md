# PATCH 14: Evidence receipts and ledger anchoring

**Track:** Year · **Estimate:** 3 days · **Depends on:** 06 · **Branch:** `patch/14-receipts`

## Goal
Let a person prove a file existed at a time without giving Nancy the file, and anchor ledger heads externally to defeat the truncation attack from Patch 06.

## Fixed decisions
- The file never leaves the user's machine; only its hash does.
- Two anchoring routes are documented: OpenTimestamps and an RFC 3161 timestamp authority. Pick per use, record the trade-offs.
- Docs first, then a small CLI. This is not a product.

## Steps
1. Re-read the current OpenTimestamps and RFC 3161 docs (Patch 01 notes). Record cost, trust assumptions, and what verification needs (OpenTimestamps verification needs a Bitcoin node or a trusted calendar server; note its self-described alpha status if still true).
2. CLI group `nancy receipt`: `hash FILE` (SHA-256, streaming), `stamp HASH --method ots|tsa`, `verify RECEIPT FILE`.
3. Anchor ledger heads: `nancy ledger anchor PATH` stamps `head()` and stores the receipt next to the ledger. Add a periodic job example.
4. Extend the ledger verifier: if anchors exist, check that the anchored head is still reachable in the chain, which catches truncation back past that point.
5. Write `docs/guides/evidence-receipts.md` in plain Spanish and English for non-technical users: what a hash is, what a receipt proves and does not prove (time of existence, not truth of content).
6. Ask Kamanau's lawyers how a receipt would be weighed in a recurso de protección (sana crítica applies) and note the pending time-stamping bill (Patch 01).

## Acceptance checklist
- [ ] A receipt verifies for the original file and fails for a modified one
- [ ] Truncation behind an anchored head is detected
- [ ] Guide reviewed by a non-technical reader
- [ ] Legal question recorded and answered or still open

## Pitfalls
Saying a timestamp proves a document is true. It proves it existed by then.
