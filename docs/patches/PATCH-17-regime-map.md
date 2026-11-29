# PATCH 17: Chile regime map

**Track:** Year · **Estimate:** 4 days · **Depends on:** 01, 03 · **Branch:** `patch/17-regime`

## Goal
A dated, sourced map of which Chilean rules cover which kinds of incident, and where they fall between regimes, with the October 2027 switch from the old data law to the new one.

## Fixed decisions
- Facts about law come from primary sources and Kamanau's lawyers, not from summaries or from the assistant.
- Link to the Externado database for instruments instead of copying it.
- Every statement carries a date and "as of".

## Steps
1. Build `regime/instruments.yaml`: constitutional reform (Law 21.383), Law 19.628 (until the new law applies), Law 21.719 and its postponement law, consumer law, health authority rules, the neurorights bill with its verified status, relevant court decisions.
2. For each incident type in the taxonomy, record which regimes plausibly apply and which gaps exist (for example: inferred mental data from non-medical devices, models trained on user data).
3. Add a timeline of effective dates and the Agency's installation.
4. Have Kamanau's lawyers review every row. Mark each as `reviewed` or `unreviewed`; publish only reviewed rows.
5. Generate a human-readable page and a machine-readable file.

## Acceptance checklist
- [ ] Every row has a primary source and an as-of date
- [ ] Lawyer review recorded for published rows
- [ ] Bill status verified from the Chamber site

## Pitfalls
Presenting a gap as a legal conclusion. It is an analysis to be reviewed.
