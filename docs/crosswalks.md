<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Crosswalks

A crosswalk records how Nancy's taxonomy terms line up with someone else's list, so that Chilean
cases can later reach a global tracker and be compared with research on company policies. These are
**draft mappings made by the project**. Nobody outside it has reviewed them, and no publisher named
here has endorsed them. Gaps are listed in [`crosswalk-gaps.md`](crosswalk-gaps.md).

```bash
cargo run -- taxonomy crosswalk-check      # or: make crosswalk
```

## Targets

| Target | Mappings | Local copy of its ids | State |
|---|---|---|---|
| OECD common AI incident reporting framework | [`oecd.yaml`](../taxonomy/v0/crosswalk/oecd.yaml) | [`targets/oecd.yaml`](../taxonomy/v0/crosswalk/targets/oecd.yaml) | Draft. The list was read from a **secondary** source (below) |
| ISO/IEC 25870 | [`iso-25870.yaml`](../taxonomy/v0/crosswalk/iso-25870.yaml) | none | **Pending**: unpublished, nothing mapped, no alignment claimed |
| Science investigation, policy-coding columns | [`science.yaml`](../taxonomy/v0/crosswalk/science.yaml) | [`targets/science.yaml`](../taxonomy/v0/crosswalk/targets/science.yaml) | Draft |
| Externado instruments database | [`externado.yaml`](../taxonomy/v0/crosswalk/externado.yaml) | [`targets/externado.yaml`](../taxonomy/v0/crosswalk/targets/externado.yaml) | Draft |

## Reading a mapping

`from` is a Nancy item: an axis (`context`), a term (`harm_type.surveillance`), a case-record field
(`case.title`) or a clause tag (`tag.model_training`). `to` lists target ids, `element` or
`element/value`. `relation` describes **the target compared with the Nancy item**:

| `relation` | Meaning |
|---|---|
| `exact` | Same meaning. One target only, and only where the target's definitions were read |
| `broader` | The target is broader than the Nancy item |
| `narrower` | Each listed target is narrower than the Nancy item |
| `partial` | They overlap; neither contains the other |
| `none` | No counterpart. `to` is empty and `note` says why |

Every mapping carries `sources`: where the target element is defined, plus `authors' judgement` for
the choice of relation, which is ours.

**Extensions** are Nancy axes a target cannot express. For OECD they are `data_layer`, `permanence`
(structural or functional), `consent_quality`, `regime` and `remedy_status`.

Mappings never go inside the axis files; the taxonomy validator rejects a `crosswalk` key there.

## What `crosswalk-check` does and does not do

It fails if:

- a `from` or `to` id does not exist;
- a mapping lacks a relation or a source, or breaks a rule in the table above;
- an axis is neither mapped nor listed as an extension, or has a term with no decision (so adding a
  term makes the check fail until someone decides where it goes);
- one clause tag is mapped in a file and another has no decision;
- a mapped file has no local target list, or a file is misnamed.

It runs offline. It **does not** show that a local list matches what the publisher says today, or
that a relation is right. To update a list, read the source again, change the file, set
`retrieved`, and re-run the check. A whole-axis mapping (for example `context`) covers terms added
later without asking, so revisit those by hand.

## Clause tags

[`clause_tags.yaml`](../taxonomy/v0/clause_tags.yaml) holds eight **provisional** tag ids so the
Science columns have something to map from. Seven come from the goal of
[Patch 15](patches/PATCH-15-clause-tagging.md); `brain_data_mention` was added because one Science
column needs it. Patch 15 writes the definitions and examples in English and Spanish.

## Attribution

### OECD

OECD (2025), *Towards a common reporting framework for AI incidents*,
<https://doi.org/10.1787/f326d4ac-en>, licensed under
[CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).

> This is an adaptation of an original work by the OECD. The opinions expressed and arguments
> employed in this adaptation should not be reported as representing the official views of the OECD
> or of its Member countries.

What was changed: only criterion names, the mandatory flags and the value lists of criteria 10, 11,
14 and 27 are kept; the ids `c01` to `c29` and every mapping are Nancy's.

On 2026-12-05 the paper's [PDF](https://one.oecd.org/document/DSTI/DPC/GPAI(2024)5/FINAL/en/pdf) was reached
through a summarising fetch tool: it gave the same 7 mandatory criterion numbers, but paraphrased the
names, so the list has still not been compared word for word.

**Not checked against the paper.** The publisher's site refused the automated fetch, so the list was
read on 2026-12-01 from an OECD Secretariat
[slide deck of 9 Feb 2026](https://docbox.etsi.org/Workshop/2026/02_ETSIAIDATACONF/S00_KEYNOTES/DAY1_KEYNOTE_OECD_INCIDENTS_PERSET.pdf)
on the ETSI document server. The deck is headed "Restricted Use". Before relying on or publishing
the OECD mapping, open Table 2.2 of the paper, compare all 29 names and 7 mandatory flags, then set
`verification: primary` and cite the paper in place of the deck.

### Science investigation

Column names from the data dictionary in the reporter's
[write-up on the Pulitzer Center site](https://pulitzercenter.org/node/38219) (16 Nov 2026). No
licence for the dictionary was stated and the coded dataset was not found. Nancy keeps column names
and allowed values only.

### Externado

Red Iberoamericana de Neuroderecho y Neuroética (2026), *Instrumentos regulatorios iberoamericanos
sobre neurociencia y neurotecnología* [database], Universidad Externado de Colombia,
[database page](https://www.uexternado.edu.co/red-iberoamericana-de-neuroderecho-y-neuroetica/base-de-datos-instrumentos-regulatorios-iberoamericanos-sobre-neurociencia-y-neurotecnologia/),
read 2026-12-01. No licence for the database was seen. Nancy keeps ids, short official identifiers
and links; it does not copy summaries or status values. How ids are formed:
[ADR-0007](decisions/ADR-0007-crosswalks.md).
