# GlobaLeaks status configuration (Patch 12)

Synthetic. Nothing here came from a running GlobaLeaks instance or from a real report.

| File | What it is |
|---|---|
| `statuses.json` | The statuses and sub-statuses the case lifecycle needs, in Nancy's own file format (`nancy-globaleaks-statuses`). |
| `synthetic-status-export.json` | An example of the counts-only export the drift report reads (`nancy-globaleaks-status-export`). Its `as_of` is far in the future so that it matches the demo ledger whenever the demo runs. |

Check the configuration with `nancy lifecycle check-config deploy/globaleaks/statuses.json`.
The decision behind all of this is [ADR-0008](../../docs/decisions/ADR-0008-case-lifecycle.md).

## What is configured, and why these statuses

Five statuses, one for each step a person takes **inside** the intake tool: Reported, Triaged,
Legal route chosen, Request sent, and the built-in Closed. There is deliberately no status for a
response, an order, an attestation or a challenge. Those happen outside the intake tool, and the
ledger is their only record. A status for them would invite the intake tool's screen to become the
record of steps it cannot see.

Closed has four sub-statuses, all labelled `Nancy: ...`. The drift report counts only reports
closed with one of them, so a report closed for another reason in the intake tool is not mistaken
for a Nancy case. The reason a case closed stays in the intake tool; the ledger records only that
it closed.

## How the files relate to GlobaLeaks

The field names follow GlobaLeaks' own tables: a status has an `id`, a `label` per language, an
`order` and a `tip_timetolive`; a sub-status has the same plus the id of its status. They were read
in the GlobaLeaks source (`backend/globaleaks/models/__init__.py`) on 2026-12-02. A status in
Nancy's format may leave `tip_timetolive` out; a sub-status must give it. **These files are not GlobaLeaks backups or API payloads**, and they were not tested
by loading them into a GlobaLeaks instance. The step that does that, and that exports the
configuration of a real test instance, is still open (ADR-0008, "Open points").

Ids here are made up. In a real instance GlobaLeaks creates the ids; the drift report finds Nancy's
statuses by their English label, so the ids never need to match anything.

## What the export must not contain

The export holds counts and nothing else. It has no field for a report id, a receipt, a user or a
case id, and `nancy lifecycle drift` refuses a file that has one. Nothing may map a report to a
case (red line 9). Whoever prepares the export reads the number of reports per status off the
intake tool's own screen or database and writes the counts and the time they were read.

## Check before real use

- **`tip_timetolive`.** Every sub-status here says `0`, which is the default GlobaLeaks gives it.
  What `0` and `-1` do to how long a closed report is kept was not verified (the file that uses it
  could not be read). It is a retention setting for report data. Test it in a
  throwaway instance and decide it with the data controller before the first real closure.
- **The built-in statuses.** GlobaLeaks also has built-in `new` and `opened` statuses. Whether
  `Reported` should be the built-in `new` instead of a status of its own was not tested.
- **Spanish labels** wait for a native reviewer, like all Spanish text in this repository.
