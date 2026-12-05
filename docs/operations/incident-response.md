# Incident response

Part of the [operations manual](README.md). It extends [threat model, section 7](../security/threat-model.md#7-our-own-incident-response).

**Every legal duty here is unanswered** (who must be told, by when: open question 20; legal hold: open question 17). Times are proposals.

## Contact sheet (keep outside git, on paper too)
Security contact · maintainer · deputy · custodian A · custodian B · lawyer · whoever controls the intake tool · hosting provider. Reports from outside arrive as described in [SECURITY.md](../../SECURITY.md).

## The first hour
1. **Write down what you saw**, with the time. No names of reporters, no report content, no keys, no case ids in notes that leave the host.
2. **Stop writes**: stop the scheduled jobs; nobody appends, promotes or shreds.
3. **Keep the evidence.** Copy the affected files aside. Do not "clean up", reinstall or delete.
4. **Unplug the KEK medium** if it is mounted.
5. Tell the maintainer (or deputy) and **a lawyer**. Open a numbered incident record.
6. Do not contact a company, and do not publish anything yet.

**No automatic shredding in a panic.** Destroying records may destroy evidence. A custodian shreds during an incident only after a lawyer has been asked about a hold.

## Severity (proposal)

| Level | Meaning | First answer | Lawyer |
|---|---|---|---|
| 1 | A reporter may be identifiable, or keys or record content may be exposed | Same day | At once |
| 2 | Integrity in doubt (ledger or anchors), or a control found not to work | 1 working day | Yes |
| 3 | A weakness with no sign of use | 5 working days | If it touches a red line |

## Specific cases

### A KEK may have been seen
Includes a lost medium and a custodian's compromised machine.
- Assume that anyone who also had **any copy** of the key store and payload store can read every record in them, including records shredded after that copy was made.
- Find out which copies could have been reached (hosts, backups, media).
- Ask the lawyer whether any record must be preserved. Then [rotate](key-management.md#rotating-the-kek) and destroy the old material. Rotation protects what comes next; **it does not take back what was copied.**
- Reporters at risk: Kamanau decides whether and how to tell them, through the intake tool. Nancy does not know who they are.

### The ledger does not verify
Follow [a damaged ledger](backups-and-restore.md#a-damaged-ledger). Only a half-written last line is a likely accident.

### An anchor check fails
The ledger was cut or rewritten behind an anchor, or the anchors folder does not belong to this ledger.
- Verify the other copies (second party, backups) against the **off-site** anchors with `--anchors` and `--ca-file`.
- Find the newest copy that passes. Compare entries after the last common head: they show what was changed.
- Treat the host as compromised until shown otherwise.

### `promote audit` or `lifecycle status` reports a problem
An entry was written around the gate or the state machine, or a shred is claimed that destroyed nothing. Do not "fix" the ledger; entries are never edited. Find who had write access. If a shred is claimed and the key is still there, run `nancy shred replay` after the lawyer agrees, and find out how the entry was written.

### The host is compromised
Disconnect it. Treat KEK copies that were mounted there as seen. Build a **new** host from a release you can check, restore following [the order](backups-and-restore.md#restoring), rotate.

### Real personal data in the repository, CI or an issue
(red line 6)
- Tell the security contact privately. Do not quote the data anywhere.
- Remove it, including from git history, and ask GitHub support to remove cached views; delete CI logs and artifacts that hold it.
- Treat it as exposed: forks and clones cannot be recalled. The lawyer decides about notices.

### An order, request or visit from an authority or a company
Nothing is destroyed, handed over or promised by anyone but through the lawyer. [What the technology can and cannot produce](../security/threat-model.md#6-legal-compulsion).

### A vulnerability report
Follow the [disclosure policy](../../SECURITY.md#what-happens-next). Reproduce it with synthetic data only.

### A dependency advisory
`cargo deny check` (CI) names it. Check whether Nancy uses the affected part, update or pin, release.

## Afterwards
- Publish a plain advisory when it is safe: what happened, which kinds of data, what changed. No personal detail, no speculation. Use a GitHub security advisory for a code fault.
- Add the lesson to the [threat model](../security/threat-model.md), and to the [red lines](../security/red-lines.md) if a new one appeared.
- Add a test that would have caught it.

## Incident record (outside git)

| Field | |
|---|---|
| Number, opened, closed | |
| Reported by (role), and how | |
| Level | |
| What was seen | |
| Stores and time window affected | |
| Lawyer told (date), hold decision | |
| Actions, each with date and role | |
| Ledger head before and after | |
| Advisory (link) or why none | |
| Lesson, and the change that carries it | |

## Exercise
Once a year, walk through one case above with the people in the role register, using synthetic data. Record what failed.
