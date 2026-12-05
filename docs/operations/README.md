# Operations manual

For whoever runs Nancy: at Kamanau or at another host. Written in Patch 20.

> **Status: draft. Nancy is not ready for real reports.** No independent security review has taken place, no lawyer has set retention periods, and no person other than the author's AI assistant has followed these pages. See [Before any real data](#before-any-real-data).

| Page | What it covers |
|---|---|
| [Deployment](deployment.md) | The host, installing, first setup, scheduled work, updating |
| [Key management](key-management.md) | The KEK, two custodians, the escrow copy, rotation, loss |
| [Backups and restore](backups-and-restore.md) | What to back up, retention and purge of the key store, restoring, the restore drill, a damaged ledger |
| [Incident response](incident-response.md) | The first hour, specific cases, the record to keep |
| [Project end and destruction](project-end.md) | The destruction schedule, when the project closes or goes unmaintained |

Elsewhere: [anchoring the ledger](../guides/ledger-anchoring.md), [what shredding does and does not do](../security/shredding-limits.md), [vulnerability disclosure](../../SECURITY.md), [release procedure](../release.md), [handover](../handover.md), [guides for each user group](../guides/users/README.md).

Nothing in these pages is legal advice. Every number of days, months or people is a **proposal** until Kamanau and its lawyers set it (open questions 15, 18 and 62 to 68).

## Who has which role

The ledger records a **role**, never a name. Nancy cannot check that the person typing is the person who holds the role (threat model R1). The list of which person holds which role is kept by the host **outside this repository**.

| Role | In the ledger | What this person does | Holds | Must not also be |
|---|---|---|---|---|
| Recipient | `recipient` | Reads reports in the intake tool; fills in the promotion form | Intake account | Second approver of their own promotion |
| Second approver | the form's second approver (a human role other than the proposer's) | Checks a flagged or blocked record before promotion | Nothing extra | The proposer |
| Custodian A | `custodian` | Runs decrypt, shred, replay and rotation | The working KEK | Custodian B |
| Custodian B | `custodian` | Holds the escrow copy of the KEK; takes part in rotation and drills | The escrow KEK | Custodian A; the person who holds the only key store backups |
| Lawyer | `lawyer` | Legal holds, legal route, requests, attestations; reviews the regime map | Nothing technical | |
| Maintainer | `maintainer` | Code, host, updates, releases, ledger backups, anchoring | Host administration | A custodian (target: no standing access to keys) |
| Deputy maintainer | `maintainer` | Can do everything the maintainer does when they cannot | Host administration | |
| Security contact | none | Receives vulnerability reports and incidents ([SECURITY.md](../../SECURITY.md)) | Repository security access | |
| Scheduled job | `system` | Anchoring and checks. Never decides anything | No keys | |
| Auditor | none | Checks a copy of the ledger and anchors under agreement | A copy of the ledger | Anyone above |

**The smallest honest staffing is four people:** two custodians, a maintainer who is not a custodian, and a lawyer; the recipient may be a custodian or the lawyer. With fewer, say which separations are missing in the role register, and treat the controls that depend on them as absent.

**Key custody never rests with one person.** That is the pitfall the Patch 20 guide names. If only one custodian exists today, appointing the second comes before storing the first real record.

### Role register (copy this, fill it in, keep it outside git)

| Role | Person | Since | Deputy | Contact | Training done (date) | Access removed (date) |
|---|---|---|---|---|---|---|
| Custodian A | | | | | | |
| Custodian B | | | | | | |
| Maintainer | | | | | | |
| Deputy maintainer | | | | | | |
| Lawyer | | | | | | |
| Recipient(s) | | | | | | |
| Security contact | | | | | | |

When a person leaves: remove host and repository access the same day; if they ever held a KEK, [rotate it](key-management.md#rotating-the-kek).

## Before any real data
All of these, written down with a date. **None is done today.**

- [ ] An independent security review is received and its high findings are fixed ([brief](../security/independent-review.md)).
- [ ] A lawyer has answered, in writing, open questions 7 (is shredding deletion), 15 (retention), 17 (legal hold), 18 (personal data, controller) and 19 (hosting and compulsion).
- [ ] The intake tool runs, and assumptions AS1 and AS2 of the [threat model](../security/threat-model.md) were checked on it.
- [ ] Two custodians are named; the escrow copy exists and was used once to open a record.
- [ ] A [restore drill](backups-and-restore.md#restore-drill) and a rotation drill were done on the host with synthetic data.
- [ ] The anchoring job runs, and someone is named who reads its failures.
- [ ] The disclosure channel was tested by sending a test report ([release procedure, step 1](../release.md#1-before-the-first-release)).
- [ ] The role register is filled in.
- [ ] The deletion-evidence protocol (Patch 08) is built, or the host has decided in writing to run without it.

## What Nancy does not give you
- No server, no accounts, no access control of its own: file permissions and the host do that.
- No authentication of roles. Anyone with write access can append as any role.
- No log of who ran a command. Keep the operations log below.
- No legal hold. A person checks before shredding.

## Operations log
Keep one, outside git, with **no report content, no keys and no case ids**: date, role, what was done (backup, purge, shred count, replay, rotation, drill, update, incident number), the ledger head (`seq` and `entry_hash`) after it, and the result.
