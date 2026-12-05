# Security docs

Written in Patch 02, expanded in Patch 20.

- [`threat-model.md`](threat-model.md): assets, actors, trust boundaries, threats with mitigation and enforcement, legal compulsion, incident response, what we do not claim. Started from [`threat-model-outline.md`](threat-model-outline.md), which stays as the template.
- [`data-protection-design.md`](data-protection-design.md): every stored item with purpose, class, location, retention, destruction and readers; small-count and rare-case rules.
- [`ledger-guarantees.md`](ledger-guarantees.md): what the case ledger does and does not prove, including the truncation limit.
- [`red-lines.md`](red-lines.md): things Nancy must never do, each with an enforcement note.
- [`review-log.md`](review-log.md): the external reader's brief and comments log. No external review has happened yet.
- [`independent-review.md`](independent-review.md): the brief, severity scale and findings register for the independent security review (Patch 20). **Not commissioned.**
- [`pre-review-2026-12-05.md`](pre-review-2026-12-05.md): an AI-assisted clean-up pass before that review: five findings fixed, others left open. Not an independent review.

Running Nancy: the [operations manual](../operations/README.md). Reporting a vulnerability: [`SECURITY.md`](../../SECURITY.md).

Status: draft 0.1. Many controls are designs for later patches, and the documents say which.

## Proposed reporter groups (confirm with Kamanau)

1. **Affected consumers**: people who used a headset, app or platform and think their mental or biometric data was misused.
2. **Monitored workers**: people required by an employer to wear or use neuro or biometric monitoring.
3. **Guardians reporting for minors**: parents or lawyers acting for a child (the Roblox case type).

Possible fourth group: **company insiders**. Defer until Kamanau says they want this; it raises different risks.
