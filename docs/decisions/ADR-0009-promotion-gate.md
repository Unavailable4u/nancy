# ADR-0009: Promotion gate: how a confidential report becomes a de-identified record

- **Status:** proposed. **Not signed off.** The severity table, the list of quasi-identifiers and the threshold *k* below are drafts for Kamanau to change, and the patch's last acceptance item (an external security review before any real use) has not happened.
- **Date:** 2026-12-02
- **Decided by:** maintainer, on review of the Patch 13 pull request, with Kamanau for the rules in section 4 of the data-protection design. Drafted with AI assistance (see the PR).

## Context
The [Patch 13 guide](../patches/PATCH-13-promotion-gate.md) fixes three things: no automatic export, no scheduled job and no pull of reports; the recipient fills in a Nancy form with taxonomy values and coarse dates only, no free text; and a second person approves if staffing allows, with the exception recorded otherwise. It asks for a risk checklist, a uniqueness warning, a confirmation per flagged item, and a `promoted` ledger event over a record sealed with its own key.

What the repository already held when this was written:
- A `promoted` event type and a lifecycle state, but **no gate**: `nancy lifecycle transition --event promoted` wrote the event with a bare transition record and no check of any kind.
- The incident schema (Patch 05): a `record_id`, a `taxonomy_version`, an `occurred_period` and ten axes, each a list of taxonomy terms. No free-text property, `additionalProperties: false`.
- Per-record keys and an atomic check-then-append under the ledger's lock (Patches 07 and 12).
- Rules for the checklist in [`data-protection-design.md`](../security/data-protection-design.md) section 4 (RC-1 to RC-8, SC-3), and red lines 4, 10 and 17.
- Patch 01's finding that recipients have no scripted access, so the gate is a manual form (`docs/research/verification-notes.md`).

## Options considered

**How the form reaches Nancy**
- Flags on the command line (`--harm-type surveillance ...`). Refused: arguments land in the shell history and in process listings, and the design says the form output exists only in memory (section 3A: "never written to disk in plaintext"). `nancy shred add` reads its payload from a file or standard input for the same reason.
- An interactive prompt. Good for a person, more code, and not needed to meet the patch. Left as a possible later step.
- JSON on standard input (or a file), validated strictly, with `nancy promote template` printing the blank form and the allowed values. Chosen. A form saved as a file is a plaintext copy, which the help says not to make; Nancy cannot stop someone doing it.

**Where the override and the approvers are recorded**
- As their own ledger events (`override_logged`, `promotion_approved`). This is what red line 17's wording suggests. Refused *for this patch*: the ledger has a closed list of event types and exactly nine fields, mirrored in a second verifier (`scripts/verify_ledger.py`) and in shared test vectors, and an entry has one `actor_role`, so a second approver's role has nowhere to go. Changing that is a format change with its own ADR (ADR-0003).
- In the sealed record that the `promoted` entry commits to. Chosen. The commitment is in the ledger, so the decision cannot be changed afterwards without breaking it; the roles and the flags are in the record, so reading them takes the KEK. `nancy promote audit` lists them.

**What a flag demands**
- Everything flagged needs an override (red line 17 read literally). It would make an override routine and so meaningless.
- Everything flagged needs only a confirmation (Patch 13 steps 4 and 5 read literally). The data-protection design says a rare combination "needs a logged override with a second approver" (SC-3).
- Two severities. Chosen: *flagged* needs a recorded confirmation per item; *blocked* needs a recorded override and a second approver. One `match` (`Flag::severity`) holds the table, and the tests list every flag's severity separately.

**What a second approver is**
- A signature or token from a second person. Needs keys and an enrolment story that Patch 20 owns. Refused for now. *(Patch 20 did not build it: approval is still not authenticated, open question 34.)*
- A role named in the form, checked to be a human role other than the proposer's. Chosen. It records the claim; it cannot prove it.

**How the uniqueness check finds earlier records**
- Keep a plaintext index of combinations. Refused: it would be a second copy of record content outside the payload store.
- Open every earlier promoted record under the key store and compare. Chosen. It needs the KEK, and the cost grows with the number of records, which is small here.

## Decision

### The form
A JSON object: `occurred_period` (a year or a year and month), one list of term ids for each taxonomy axis, a `checklist` of three yes-or-no questions, and an optional `decision`. Nancy adds `record_id` (random, from the operating system, never derived from anything: red line 9) and `taxonomy_version`. Unknown fields, terms that are not active, repeated terms, a missing field and an unanswered question are all refused, and **every problem is reported together without quoting anything the person typed**. The template has `null` for every question, so a form handed back unfilled is refused instead of being read as "no". A hand-written validator (`validate_record`) checks the finished record against the same rules as the generated schema, and a test runs both on a set of good and bad records and requires the same verdict.

### The checklist
Five flags. Two come from what the recipient attests, because no taxonomy field can hold them; one from the record's values; one from comparing it with earlier records.

| Flag | Comes from | Rule | Demands |
|---|---|---|---|
| `public_matter` | checklist: the matter is public, or the reporter said they will go public | RC-1 | override, second approver |
| `rare_combination` | fewer than *k* promoted records, counting this one, share its period, `affected_group`, `context` and `harm_type` | SC-3 | override, second approver |
| `minor` | `affected_group` has `minor`, or `consent_quality` has `guardian_consent_missing` | RC-3 | confirmation, **and** a real second approver |
| `small_employer` | checklist | RC-2 | confirmation |
| `unique_timing` | checklist: the timing matches a public date | RC-5 | confirmation |

*k* is `K_PLACEHOLDER = 5`, **a placeholder** until Patch 18 sets it with Kamanau. It is a constant, not a command line option, because a flag anyone could lower, with no second approver, would be a way round the check; the library raises a value below 2 to 2, because with *k* = 1 no group is ever too small and the check would silently do nothing. The value used is written into each record. The list of compared fields is a proposal: the design lists product, region, employer-size band and age band, and the schema has none of them. The period is compared exactly as recorded, which can only make groups smaller.

An earlier record is compared only if it passes the same checks as the audit. A payload written around the gate is not counted, because counting it would let anyone with the KEK raise a group's size and take a flag away. An entry that is not counted can only add flags, never remove one, and the output says how many there were.

### What is written
Under the ledger's exclusive lock, with the history that lock verified (`append_with_payload_guarded`), so none of it can be undone between the check and the append:
1. `system` is refused as the person promoting (red line 4).
2. The lifecycle state machine must allow `promoted`: from `triaged`, once.
3. The checklist runs, including the uniqueness check.
4. The decision must cover it: each flagged item in `acknowledged`, each blocked one in `overrides`, nothing listed that was not raised, a second approver in a human role other than the proposer's, or the exception `no_second_person_available` where no flag needs a real one.
5. The record is validated against the schema, sealed with a fresh key and salt, and appended as a `promoted` entry. The payload holds `kind`, `v`, the lifecycle transition record, the record, and a `gate` section of codes, roles, yes-or-no answers and integers. No text.

A refusal at any step leaves the ledger, the key store and the payload store as they were; tests compare every file.

### Closing the way round
`record_transition` now refuses `promoted` (`LifecycleError::PromotionNeedsGate`), so the lifecycle command no longer writes a promotion with no check. The low-level tools (`nancy ledger append`, `nancy shred add`) still can, as they can write any event; this is the same position Patch 12 took for illegal lifecycle steps. `nancy promote audit` is what finds it: an entry with no key, or a payload that is not a valid record of the gate, or a record whose decision does not cover its own flags, is a problem and exits 1. The audit cannot recompute `rare_combination` from a record alone, so a forged record that leaves that flag out is not caught by it.

## Consequences
- Changing what a flag demands is one edit in `Flag::severity` and one in the test table.
- `promoted` is no longer reachable with `nancy lifecycle transition`. Two tests and one demo script that used it now use the gate, or no longer promote.
- A ledger written before this patch that holds a `promoted` entry from a plain transition will fail the audit with "not a record made by the promotion gate". That is correct and needs a decision for each such entry (shred it, or accept it and say so).
- The overrides are readable only with the KEK, and they are destroyed with the record if it is shredded. Whoever reviews overrides at each release does it with `nancy promote audit` before shredding, or keeps the output.
- **Roles are labels.** Nothing here shows that two different people were involved, or that the person who typed the form is the person in the role. The output says so each time.
- The recipient's answers to the three questions are not checked, and cannot be.
- While few records exist every record is rare, so every promotion needs an override and a second approver. That is what SC-3 says ("effectively nothing is publishable at first"); the output repeats it.
- **The time of promotion is not protected.** The `promoted` entry carries the ledger's second-level `ts`, which can be set beside the intake tool's own logs (threat I3). Recording it at day granularity or coarser, or promoting in batches after a delay (RC-4), needs a change to ADR-0003 and is not done here.
- **No withdrawal token.** The design proposes a random token handed to the reporter so a record can be shredded on request (section 6; open question 21). It is not part of the patch's steps and is not built.
- Tests run synthetic records only. The patch was built with Rust 1.100 (the repository asks for 1.89 or newer) and not run against a real GlobaLeaks instance or real reports.

## Open points
For Kamanau (also in `docs/open-questions-for-kamanau.md`, questions 33 to 38):
1. **The severity table.** Is a rare combination *blocked* (override and second approver, as SC-3 says) or only *flagged* (a confirmation, as Patch 13 step 4 says)? Should `public_matter` be overridable at all, given RC-1 says the report is not promoted?
2. **Who may promote and approve**, and whether approval must be authenticated (extends question 29).
3. **The list of quasi-identifiers and *k*** (Patch 18), and whether the period should be generalised.
4. **The time of promotion** (threat I3, RC-4).
5. **Whether overrides should be their own ledger events**, which needs a format change.
6. **The withdrawal token** (question 21).

For the maintainer:
7. **An external security review** is required before any real use (acceptance checklist). None has been asked for.
8. **Whether the gate should be interactive.** A prompt would avoid putting the filled-in form in a file at all.
