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
