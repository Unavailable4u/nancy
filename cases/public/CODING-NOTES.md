<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Coding notes

Where the taxonomy was hard to apply, and where two coding passes disagree. Taxonomy refinements that follow from this file go into a separate commit that bumps the taxonomy minor version (see `taxonomy/v0/CHANGELOG.md`).

Taxonomy version coded against: **0.1.0**. First pass: **30 Nov 2026**.

## Status of the blind re-code

**Not done yet.** The patch calls for a second pass at least 48 hours after the first, made without looking at the first pass, and a comparison. Earliest date: **2 Dec 2026**.

How to do it:

1. Copy each case file to a scratch folder outside the repo, and delete its whole `coding:` block. Keep the sources.
2. Re-read the cited sources, code all ten axes again, and save the result without opening the first pass.
3. Compare axis by axis with `diff` or by eye. Fill the table below, one row per disagreement. A disagreement is a different set of values on an axis, or a confidence two steps apart.
4. For each disagreement decide: the coding was wrong (fix the case file), the sources do not settle it (lower the confidence, add an open question), or the taxonomy term is ambiguous (add a row to the friction list and propose a wording change).
5. Make the taxonomy changes in a follow-up commit and bump the minor version.

| Case | Axis | First pass | Blind pass | Resolution |
|---|---|---|---|---|
| | | | | |

## Friction found during the first pass

These are not disagreements; they are places where a term did not fit and a choice had to be made. Each is a candidate for the follow-up commit.

1. **No `unknown` or `other` on several axes.** `harm_type`, `context`, `data_layer` and `regime` have no way to say "the record does not say". The Worldcoin case has `harm_type: []` with a note because of this. Consider an `unknown` term on each, as `permanence` and `harm_status` already have.
2. **`right_affected` has no term for general privacy or bodily integrity.** The terms are about mental privacy and integrity, data protection and consumer rights. In the Worldcoin and Roblox cases the court or the petition names physical and psychological integrity and private life for a face or iris scan, which is not a mental or neural matter. Both cases use `other` next to `data_protection`. Consider a term such as `privacy_bodily_integrity`.
3. **`regime` stops at article 19 no. 1.** The Emotiv ruling relies on article 19 nos. 1 and 4, and cites Law 20.120 article 11 (consent for research). Neither has a term. For Worldcoin and Roblox the sources name the right but not the article, so `const_art19_n1` is coded at `low` confidence.
4. **`harm_status` mixes "harm alleged" with "violation found".** In the Emotiv case the court found a rights violation tied to selling the device without authorizations, but none of the data harms the claimant alleged is described as having happened. It is coded `potential`. The axis definition ("the harm described has already happened") does not say which harm counts.
5. **`remedy_status` allows a history, but reads as a current state.** The Worldcoin case has `order_issued` and `attestation_received`, in that order of importance rather than of time: the company's certificate came before the order and was found insufficient. Consider whether the axis should record the latest stage only, with the certificate finding handled by the deletion-evidence work in Patch 08.
6. **`context` for Emotiv.** `consumer_recreational` and `wellness_nonmedical` both fit a consumer EEG headset. The sources show the health authority treated the device as needing no sanitary registration, so `consumer_recreational` is coded. `research` is added only because the claimant alleges research retention.
7. **`data_layer` for a facial age check.** Raw image, derived value (an estimated age) and template are all possible, and the sources say only that images and video are deleted after processing. Coded `raw_signal` at `medium`.
8. **`permanence` for a face.** The definition's examples are the iris and brain anatomy. A face is coded `structural` by extension.
9. **`affected_group: adult_consumer` for Emotiv is inferred.** The sources read do not state the claimant's age. It is coded `medium` with a note.

## Source-level notes

- The Emotiv rol comes from the Poder Judicial's own news item (Rol 105.065-2023, Third Chamber). The first-instance rol in the Patch 01 notes (49852-2022) is not on either court news item read for this record, so it is an open question and not an identifier.
- The Worldcoin sources are two news reports. The Kamanau page that describes a Valparaiso proceeding gives rol numbers and dates that do not match the reporting on the Santiago case, so no identifier is recorded for Worldcoin and the discrepancy is an open question.
- The Roblox court step rests on one news report. The company's own announcement (a primary source for what the company says) confirms that Persona performs the facial age check and that images and video are deleted after processing; the report says the privacy notice allows access to images stored by Persona. The two statements are not reconciled.
