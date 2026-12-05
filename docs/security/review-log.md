# Reviewer comments log

**Status: no external review yet.** The independent security review of Patch 20 has [its own brief and register](independent-review.md), and has not been commissioned either. An AI-assisted [pre-review](pre-review-2026-12-05.md) is not an external review and does not count here. Patch 02 asks for one person outside the project to read the three security documents and comment. That has not happened. This file is where the comments and responses go. Do not tick the Patch 02 checklist item "One external reader commented" until a real entry exists below.

## Brief for the reviewer (about ten minutes)

Nancy is a layer that sits on top of a confidential-reporting tool. It stores commitments and metadata about privacy cases, never reports or identities. These documents say what could go wrong and what the code must never do. Much of it is now code; the deletion-evidence protocol is still only a design.

Read in this order:

1. [`threat-model.md`](threat-model.md): the "Read this first" box, the diagram in section 3, then skim section 4.
2. [`red-lines.md`](red-lines.md): all 17 lines.
3. [`data-protection-design.md`](data-protection-design.md): section 4 (small-count rules) and any table row that surprises you.

Please answer, in whatever form is easiest:

- What would a **company's lawyer** try first against this design?
- What would you do if you wanted to **identify a reporter** and could see the ledger, or the ledger and the intake tool's logs?
- Which claim in the documents is **stronger than the design supports**?
- Which threat is **missing**?
- Which "Policy only" item worries you most?
- Is anything unclear to a non-specialist?

Please do not send real personal data or real case details. If you find a real person's data in the repo, report it privately through [`SECURITY.md`](../../SECURITY.md).

## How to record a comment

Add a row. Say what changed in the documents, or why nothing did. Identify the reviewer by role (for example "security-minded peer"), and by name only if they agree.

| # | Date | Reviewer (role) | Document and section | Comment | Response and change |
|---|---|---|---|---|---|
| | | | | _No entries yet._ | |
