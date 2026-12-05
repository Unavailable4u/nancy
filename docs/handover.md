# Handover plan

How Nancy is passed to Kamanau, or another host, so that it runs without its author. Written in Patch 20.

> **Status: the handover has not happened.** Nobody at a host has been trained, no host staff member has run the demo, and nobody has agreed to own maintenance.

## 1. What changes hands

| Item | Today | Host needs | Done |
|---|---|---|---|
| Code repository (and the terms-collection repositories, if Patch 09 creates them) | The author's GitHub account | Transfer to a host organisation, or at least two owners from the host | |
| Security reports ([SECURITY.md](../SECURITY.md)) | Author | A named security contact and deputy with repository security access | |
| Release archive and DOI | None yet | An account the host controls ([release](release.md)) | |
| Keys | **No real key exists** | The host makes its own with its two custodians. **Never hand over a key made by the author** | |
| Data | **No real data exists** | Nothing to move | |
| Hosting, intake tool | None | Host decides (open question 6) | |
| Documents | `docs/` | Role register, contact sheet and logs, kept outside git | |

## 2. Who owns maintenance (agree in writing)

| Question | Agreed answer |
|---|---|
| Owning organisation, and the accountable person | |
| Maintainer and deputy | |
| Time per month, and who pays | |
| Custodian A and custodian B | |
| Who reviews pull requests, so no change is merged by its author alone | |
| Who answers security reports within the [targets](../SECURITY.md#what-happens-next) | |
| Who watches dependency advisories and failed jobs | |
| Who re-checks facts that age (law dates, the regime map, time-stamp services) | |
| Date of the next review of this agreement | |
| Signed (host, author) and date | |

## 3. Train two people
Two, so that neither is the only one. At least one should be able to maintain code; both must be able to run operations. Sessions of about half a day, all on **synthetic data**.

| # | Session | They do, without being helped at the keyboard | Pass when | Person 1 | Person 2 |
|---|---|---|---|---|---|
| 1 | What Nancy is and is not | Read the [README](../README.md) and "Read this first" in the [threat model](security/threat-model.md) | Can name three things Nancy does not do | | |
| 2 | Clean-machine demo | Section 4 | `PASS` line, from the documents alone | | |
| 3 | Run it | [Deployment](operations/deployment.md) first setup; add, check and shred a synthetic record; anchor with the demo authority | All commands succeed | | |
| 4 | Keys | [Escrow copy](operations/key-management.md#the-escrow-copy) and a [rotation](operations/key-management.md#rotating-the-kek) | The escrow copy alone opens a record, before and after | | |
| 5 | Recovery | [Restore drill](operations/backups-and-restore.md#restore-drill) and [a damaged ledger](operations/backups-and-restore.md#a-damaged-ledger) | `DRILL PASSED`; recovery explained | | |
| 6 | Bad day | Walk through two [incidents](operations/incident-response.md); send and receive a test security report | Record filled in | | |
| 7 | Change and release | A small documentation pull request with `make check`; [`make-release.sh`](../scripts/make-release.sh) into a scratch folder | Merged by the other person; checksums pass | | |

## 4. The clean-machine demo
This is the Patch 20 acceptance item "A host staff member ran the full demo from the docs alone".

**Rules**
- A person from the host who did not help build Nancy.
- A new Ubuntu 24.04 virtual machine with nothing of the project on it.
- Only the repository's documents. The author may watch and take notes, and **may not answer**. Every question asked is a fault in the documents: fix it, and start again on a new machine.

**What they do:** follow [Quick start](../README.md#quick-start-ubuntu) exactly, from the first line to `make demo`.

**What counts:** the last line starts `PASS:`. Today one step of twelve is skipped, because the deletion-evidence protocol (Patch 08) is not built; write that down. With `NANCY_DEMO_STRICT=1` the run fails until it is built.

**Record (put a copy in this file by pull request; role, not name, unless the person wants their name)**

| Date | Run by (role) | Machine | Commit | Result line | Time from empty machine | Questions asked | Documents fixed |
|---|---|---|---|---|---|---|---|
| | | | | _Not yet run by a host staff member._ | | | |

## 5. If the project goes unmaintained

**Trigger** (proposal): for 90 days no maintainer or deputy answers, or the owning organisation says it will stop. The accountable person writes the date down.

**Archive plan**

| Within | Step |
|---|---|
| 0 days | Decide, in writing; tell known users and the second party holding ledger copies |
| 7 days | Add to the top of the README: unmaintained since *date*; do not use for real reports. Change [SECURITY.md](../SECURITY.md) to say reports will not be answered |
| 14 days | Make a last [release](release.md) with that notice; add a new version to the archive record |
| 30 days | Stop scheduled jobs and any publishing; remove published feeds or pages, or mark them as no longer updated and no longer corrected |
| 30 to 90 days | **Any real data follows the [destruction schedule](operations/project-end.md).** This does not wait for anyone to return |
| 90 days | Make the repository read-only (archive it); close accounts that are not needed; keep the DOI record |

The licences let anyone take the code (AGPL-3.0-or-later) or the taxonomy and data (CC BY 4.0) forward. A new group starts its own keys, its own security contact and its own review.

**What must be true before the author leaves**, so that this plan can run without them:
- [ ] The host can reach the repository, the archive account and the security reports.
- [ ] Two custodians exist who are not the author.
- [ ] The accountable person has read this section and the destruction schedule.
- [ ] The author's own access, and any copy of anything non-public, is removed.

## 6. Handover checklist (Patch 20)

| Item | State on 5 December 2026 |
|---|---|
| Two people at the host trained | Not done |
| Host staff ran the full demo from the docs alone | Not done |
| Maintenance owner agreed | Not done |
| Unmaintained plan accepted by the host | Written here; not accepted |
| Independent review received, high findings fixed | Not done ([brief](security/independent-review.md)) |
| Disclosure policy live with a real contact | Policy written; private reporting to be switched on or confirmed and tested ([release, step 1](release.md#1-before-the-first-release)) |
| Release archived with a DOI | Not done ([release procedure](release.md)) |
