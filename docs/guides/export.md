<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Exporting public cases to the OECD framework

`nancy export` turns one **public** case into a record keyed by the 29 criteria of the OECD common
AI incident reporting framework. It writes a file. It sends nothing. Decision:
[ADR-0015](../decisions/ADR-0015-export.md).

**Limits, first.** The field list is a local copy read from a secondary source and not yet checked
against the paper ([crosswalks](../crosswalks.md)). The JSON layout is Nancy's own: no machine
format of the OECD's was read, and no submission route has been confirmed
([contacts](../export-contacts.md)). A record that "validates" fits the local list; it does not show
that anyone would accept it. There is no ISO/IEC 25870 export, because the standard is not
published.

## What a person writes

The case records do not hold several things the framework requires. Write them in
`export/oecd/submitter.yaml` (once) and `export/oecd/records/<case>.yaml` (per case). The three
shipped sheets are **blank**, so all three cases are blocked until someone fills them in.

| Criterion | Mandatory | Where it comes from |
|---|---|---|
| 1 Title | yes | sheet (case titles follow court captions and name parties) |
| 2 Description | yes | sheet |
| 3 How the AI system relates | yes | sheet; only `ai_system_involved: involved` can be exported |
| 4 Submitter | yes | `submitter.yaml`: the exporting organisation, never a reporter |
| 7 Supporting material | yes | the case's sources |
| 10 Severity | yes | sheet, limited by the case's `harm_status` (`unknown` leaves only `other`) |
| 11 Harm type | yes | sheet |
| 14 Affected stakeholders | no | derived through the crosswalk |
| 15 Rights | no | the case's `right_affected` terms, marked as categories and not findings |
| 29 Additional information | no | Nancy's extension fields, the rest of the coding with its confidence and notes, remedy text, open questions |
| 5, 6, 8, 9, 27 and the others | no | sheet, if you have them |

A person who is not named in the public case record must not appear in a sheet. Criterion 9 is
limited by the tool to the case's parties; free text is not checked, so read it.

## Steps

```bash
nancy export check                      # what is ready, and what blocks the rest (exit 1 if any)
nancy export preview CASE               # the draft, and its digest
nancy ledger init export.ledger.jsonl   # once; keep it apart from case ledgers
nancy export approve CASE --ledger export.ledger.jsonl --role lawyer \
    --digest <printed by preview> --out CASE.approval.json
nancy export write CASE --ledger export.ledger.jsonl \
    --approval CASE.approval.json --out CASE.oecd.json
nancy export validate CASE.oecd.json    # field list only; does not check the approval
```

Before approving, read the whole draft: no private person or minor is identified or described
beyond the public record; allegations are written as allegations; the severity and harm type are
yours; the organisation is content to be named as submitter.

An approval covers one exact record. Change the case, the sheet, the mapping or the taxonomy and
`write` refuses until someone previews and approves again.

## What the approval does and does not show

It shows that someone who could write to that ledger approved that digest, as a role. It does not
show which person (roles are labels), and anyone with write access could append such an entry.
There is no withdrawal step. Entries cut off the end of a ledger are not detected without an
anchor ([ledger anchoring](ledger-anchoring.md)).
