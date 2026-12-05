# PATCH 20: Security review, release and handover

**Track:** Year · **Estimate:** ongoing, finish by the end of the fellowship · **Depends on:** all · **Branch:** `patch/20-handover`

## Goal
An independent security review, a documented release, and a handover plan so Kamanau (or another host) can run Nancy without you.

## Steps
1. Commission an independent review of the threat model, ledger, shredding, deletion protocol and any promotion tooling. Record findings and fixes publicly where safe.
2. Write the operations manual: deployment, backups (including key store retention and purge), key rotation, incident response, who has which role.
3. Write a vulnerability disclosure policy and set a real contact (replace the placeholder in `SECURITY.md`).
4. Publish Spanish and English guides for each user group.
5. Tag a release, publish the dataset and taxonomy with their licences, and archive on a stable repository with a DOI.
6. Handover: train two people at the host, run the demo from a clean machine, and agree who owns maintenance. Document what happens if the project goes unmaintained (archive plan, data destruction schedule).

## Acceptance checklist
- [ ] Independent review report received; high findings fixed
- [ ] A host staff member ran the full demo from the docs alone
- [ ] Disclosure policy live with a real contact
- [ ] Release archived with a DOI

## Pitfalls
Leaving key custody to one person.

## Notes (5 December 2026)

**No acceptance box is ticked.** All four need a person or an outside service. What the patch could do is written; what only people can do is listed against each step.

| Step | In the repository | Still needed from people |
|---|---|---|
| 1. Independent review | [Brief, severity scale and findings register](../security/independent-review.md). An AI-assisted [pre-review](../security/pre-review-2026-12-05.md) fixed five findings and lists open ones. **It is not the independent review.** The deletion protocol is not built (Patch 08), so it cannot be reviewed yet | Commission it, receive the report, fix high findings, publish |
| 2. Operations manual | [`docs/operations/`](../operations/README.md). New: `nancy shred rotate-kek` ([ADR-0016](../decisions/ADR-0016-kek-rotation-and-handover-hardening.md)) | Appoint two custodians and fill the role register; run the drills on the host; lawyers set the periods |
| 3. Disclosure policy | [`SECURITY.md`](../../SECURITY.md), English and Spanish, contact: GitHub private vulnerability reporting | An owner confirms the feature is on (the drafter could not check), sends a test report, names who answers |
| 4. Guides | [English and Spanish, nine groups](../guides/users/README.md) | Readers from the groups, a native Spanish reader, a lawyer |
| 5. Release | [Procedure](../release.md), [`scripts/make-release.sh`](../../scripts/make-release.sh), `CITATION.cff`, [draft notes](../releases/v0.1.0.md), version 0.1.0 | Permission to publish the cases, reserve the DOI, tag, publish, archive |
| 6. Handover | [Plan](../handover.md): training, clean-machine rules and record, ownership table, unmaintained plan; [destruction schedule](../operations/project-end.md) | Train two people, a host staff member runs the demo, agree the owner |

- **Pitfall (key custody with one person):** the procedure requires two custodians with a copy each. Nothing in the code can enforce it, and today no second custodian exists.
- Questions for Kamanau: 62 to 68.
