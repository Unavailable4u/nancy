<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Public case seed set

Three Chilean cases about mental and biometric data, coded with the [Nancy taxonomy](../../taxonomy/v0/CHANGELOG.md) from public records and reputable reporting. It tests the taxonomy on real material with no reporter risk, and it is the project's first dataset.

| Case file | Subject | Public information |
|---|---|---|
| [`emotiv-insight-neural-data.yaml`](emotiv-insight-neural-data.yaml) | Brain data from a consumer EEG headset; Supreme Court, Rol 105.065-2023 | Adequate: court's own news item and the judgment text |
| [`worldcoin-iris-scan-17-year-old.yaml`](worldcoin-iris-scan-17-year-old.yaml) | Iris scan of a 17-year-old; Supreme Court ruling of 6 Jan 2025 | **Limited**: two news reports, no confirmed rol |
| [`roblox-persona-facial-age-check.yaml`](roblox-persona-facial-age-check.yaml) | Facial age check of a 12-year-old user; action reported admissible | **Limited and single source** for the court step: one news report, no rol, no decision date |

This is a seed set of three hand-picked cases. Counts from it (`nancy cases summary`) describe these records, not how common anything is.

## What a case file holds

`slug`, `title`, `jurisdiction`, `court_or_body`, `information_level`, `identifiers[]`, `dates`, `parties[]` (organisations and authorities only), `coding` (one entry per taxonomy axis), `remedy_sought`, `remedy_outcome`, `open_questions[]`, `sources[]`. The schema is [`schemas/case.schema.json`](../../schemas/case.schema.json); `nancy cases validate` enforces the rules a schema cannot express.

Reading a `coding` entry:

- `values` are term ids from that axis of the taxonomy. A case counts once per value.
- `confidence` is how well the cited sources support the value: `high` (stated in a primary source), `medium` (stated in a secondary source, or applying a taxonomy definition to facts a primary source states), `low` (an inference, or the source is thin).
- `evidence` points to a source id and a page, considerando or heading. A `phrase` is optional and at most 12 words.
- `single_source: true` is required when the only evidence is one secondary source (news, NGO, academic). It is an error on an entry that cites several sources.
- `values: []` with a `note` means the record is silent. The summary counts it as "record silent", not as a value.
- Where a record only alleges something (a petition's claims, say), the coding says so in `note`. Coding an allegation is not a finding that it is true.

`remedy_status` lists the stages the public record shows. `information_level: limited` means there is little or no primary material; such a case must list its `open_questions`.

## Rules for this dataset

1. **Only public records and reputable reporting**, each with a URL and the date it was read. At least two sources per case.
2. **Never name or describe a minor or a private person.** Use a role ("a 12-year-old user", "a parent of the minor") only where the public source does, and add no detail. Natural-person claimants are not recorded as parties. The one exception to naming is a public figure who litigates under their own name, where the court's own caption is used as the case title.
3. **No copies of articles or judgments.** Each source holds its URL, retrieval date, a SHA-256 of what was retrieved, and an archive snapshot link when one exists. Quote at most a short phrase, and prefer a location pointer.
4. **Code what the public record says, not what you think happened.** Use `unknown`, `unclear` or an empty `values` freely. Do not turn the dataset into legal analysis: taxonomy terms describe categories, not conclusions.
5. **Label thin evidence.** Single-source facts carry `single_source: true`; unconfirmed identifiers stay out of `identifiers` and go into `open_questions`.

### Source hashes and archive links

`sha256` and `archive_url` must be present. `null` means "not captured yet", and `nancy cases validate` reports how many are still `null`. To fill them in, run `scripts/hash-source.sh <url>` from a normal connection (Nancy's own code makes no network requests, see red lines 12 and 13), paste the output, and open the web-archive save link it prints. A hash only matches if the page has not changed since, which is why an archive snapshot is worth having.

## Checks

```bash
cargo run -- cases validate    # schema rules, taxonomy ids, evidence pointers; exit code 1 on problems
cargo run -- cases summary     # counts by axis value
```

Coding disagreements and taxonomy friction found while coding are recorded in [`CODING-NOTES.md`](CODING-NOTES.md).

## Licence and citation

Case records are content under [CC BY 4.0](../../LICENSE-CONTENT) (see [ADR-0001](../../docs/decisions/ADR-0001-licensing.md)). The facts come from the cited public sources, which keep their own terms; the coding and structure are the project's.

Suggested citation: *Nancy project, Public case seed set (cases/public), taxonomy v0.1.0, commit `<hash>`, https://github.com/Unavailable4u/nancy.*

## What this dataset must not contain

- Names, photos, contact details or any other identifying detail of a minor or a private person, even when a news story prints them.
- Reporter data of any kind, or anything that came through an intake tool.
- Copies of articles, judgments, or other documents.
- Statements that a company deleted data, or that deletion was verified, unless a source says so; even then, record it as the source's statement.
- Legal conclusions. Nothing here is legal advice.
