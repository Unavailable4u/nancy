<!-- SPDX-License-Identifier: CC-BY-4.0 -->
# Crosswalk gaps

Where Nancy and the target lists do not meet, as of 2026-12-01. These are candidate contributions
back to OECD or ISO work and to the other sources, and open work for Nancy. Nothing here has been
sent to anyone. Method and attribution: [`crosswalks.md`](crosswalks.md). Counts:
`cargo run -- taxonomy crosswalk-check`.

## OECD

### Nancy fields OECD cannot express (extensions)

| Nancy axis | What is missing among the 29 criteria | Candidate contribution |
|---|---|---|
| `data_layer` | The form the data took: raw signal, derived metric, inferred mental state, model-embedded, biometric template, identity-linked | A data-layer element, with neural and biometric values |
| `permanence` | Structural versus functional body or brain data | A flag on that element |
| `consent_quality` | How consent was asked for and given | An element for the circumstances of consent, kept apart from legal validity |
| `regime` | Which legal instruments a case cites | A "legal instruments cited" element |
| `remedy_status` | Request, response, litigation, order, attestation, challenge. Criterion 27 records actions taken, with values for prevention, mitigation, ceasing and remediation, but not whether an ordered remedy was attested or checked | A remedy-compliance element |

### Mandatory criteria Nancy cannot fill today

[Patch 19](patches/PATCH-19-export.md) refuses an export with a mandatory value missing. Since that
patch a person writes these in an [export sheet](guides/export.md); the case record still has no
source for them.

| Criterion | Why there is no source | To decide before Patch 19 |
|---|---|---|
| `c02` Description of the incident | The case record has no description of the incident; `remedy_sought` and `remedy_outcome` describe the response | Add a human-written, de-identified description field |
| `c03` How the AI system is related to the incident | Nancy does not record whether or how an AI system was involved | Add a field. Also decide which cases count as AI incidents at all: a mental or biometric privacy case need not involve AI |
| `c04` Submitter information | Nancy holds no submitter information in public records | Describe the exporting organisation only. Never export anything about a reporter ([red lines](security/red-lines.md)) |

The other mandatory criteria have a source, but a weak one: `c01` and `c07` are `partial`;
`c10` is `narrower` (Nancy cannot say which of the severity levels applies without a human
judgement, and `unknown` has no value); `c11` is mostly `partial`, and a case coded only
`commercialization` or `model_training_use` gets no harm type.

### Other gaps

- **Date of first known occurrence** (`c05`): the case record holds filing and decision dates only.
- **Country** (`c06`): only the jurisdiction is recorded.
- **Severity** (`c10`): Nancy records whether harm happened, not how serious it is.
- **Harm type** (`c11`): OECD values name the kind of harm; Nancy's name the data practice. No
  value for mental privacy or mental integrity was seen.
- **Affected stakeholders** (`c14`): no value for a person with a health condition or disability.
- **Rights** (`c15`): one free-text criterion; Nancy's neurorights terms would all collapse into it.
- **No term-level mapping** for `context` against `c17` (industries): the value list was not read.
- Criteria not reached by any mapping, besides those above: `c08`, `c12`, `c13`, `c16`, `c18` to
  `c20`, `c22` to `c26`, `c28` and `c29`. Most describe the AI system itself.

## ISO/IEC 25870

Nothing is mapped. ISO showed it under development at stage 20.00 on 2026-12-01, so there is no
published list. A NIST workshop slide describing a working draft mentions 36 data elements and
backward compatibility with OECD (secondary, [facts register](research/verified-facts.md)). When a
draft or the standard can be read, add `targets/iso-25870.yaml`, change the state to `mapped`, and
offer the five extension axes above as comments on the draft if there is a route to do so.

## Science policy columns

The columns describe what a privacy policy says, so `data_layer`, `permanence`, `context`,
`affected_group`, `right_affected`, `harm_status`, `consent_quality`, `regime` and `remedy_status`
are extensions here. Only `harm_type` is decided term by term.

| Clause tag | Gap |
|---|---|
| `data_licence` | No column |
| `deletion_rights` | No column. A candidate addition: this is what remedy follow-up needs |
| `anonymisation_claim` | No column |
| `model_training` | Only `partial`: "Algorithm mentioned" does not show that user data train a model |
| `sale_or_sharing` | The column records a ban on sale, not that a policy permits sale or sharing |
| `corporate_transfer` | The column covers acquisition only |

- The columns "Full company name", "Manual inspection" and "Website heavy" describe the study's own
  process and have no clause tag.
- The published dictionary lists yes/no/not specified as the values of "Full company name", which
  looks like an error. Ask the reporter, together with whether the product list can be shared
  (Patch 15, step 5).

## Externado instruments

Only `regime` is mapped; the other axes (`data_layer`, `permanence`, `context`, `affected_group`,
`right_affected`, `harm_type`, `harm_status`, `consent_quality`, `remedy_status`) are extensions.

- **No record seen** among the 33 for Law 19.628, Law 21.719, Law 19.496 or health-authority rules.
- **No Nancy term** for the international instruments (OAS declarations, Parlatino declaration and
  model law, `OEA-01`, `OEA-02`, `PL-01`, `PL-02`). They are soft law; decide with Kamanau whether
  `regime` needs a value for them.
- `foreign_law` points only at the two non-Chilean records listed as approved and in force on the day
  read (`BR-05`, `PE-01`). Statuses change; re-check.
- The page lists the Brazilian bill `BR-01` under Chile. Worth reporting to the database team.
- The database listed Boletín 13.828-19 as rejected in committee (2026). That status is **not**
  confirmed from the Chamber and is not copied into the mapping.
- Ids come from file names, so a renamed document would change them
  ([ADR-0007](decisions/ADR-0007-crosswalks.md)). Ask the database team for stable record ids.

## Not yet looked at

ETSI TS 104 158-1 V1.1.1 (March 2026), "AI Common Incident Expression", is a candidate fifth
target. Its contents have not been read, so it has no file.
