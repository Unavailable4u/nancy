# Open questions for Kamanau

These are not ours to decide. Collect answers in a shared note and record outcomes as ADRs.

## Scope and users
1. Is the scope neural data only, or mental and biometric privacy (brain, iris, face)?
2. Who are the first reporters: affected consumers, monitored workers, parents of minors, insiders? Which of these does Kamanau already hear from?
3. How do reports about minors reach us? Does it have to go through a guardian or a lawyer?
4. Which reporting mode applies when: anonymous, or identified for follow-up? (GlobaLeaks supports both, with a custodian approving identity access.)

## Systems
5. What case-management or intake tools does Kamanau already run? Is Uwazi or GlobaLeaks already in use?
6. Who would host the intake deployment, and who is the legal data controller?

## Law
7. Does crypto-shredding (destroying a key so stored data cannot be read) count as deletion under Chilean law?
8. What does "certified deletion" mean in practice in the Roblox case? Is an ISO 27001 reference achievable or a framing choice?
9. What would a court accept as evidence that deletion happened? Is a signed company attestation enough, and what challenge steps are lawful?
10. How does a cryptographic timestamp (hash anchored externally) weigh as evidence in a recurso de protección? Status of the pending time-stamping bill?
11. What are the deadlines for rights requests before and after 15 October 2027?
12. Which statute and case identifiers are correct for the Emotiv ruling (the paper and other sources disagree)?

## Research and publication
13. May we use Kamanau's public cases as the seed dataset? Any cases we must not code?
14. Who reviews the Spanish taxonomy and the tagging rules?
15. What does Kamanau want published, and what must stay private?

## Track I
16. What does the host-organisation agreement require (deliverables, IP, data handling)?

## Security and data protection (added in Patch 02)
17. Legal hold: if a case is, or may be, under a duty to preserve evidence, may Nancy shred records tied to it? Who can impose or lift a hold, and how should Nancy record it? (The Patch 06 ledger has no hold event.)
18. Are promoted de-identified records, commitments and ledger metadata personal data under the law in force today and from 15 October 2027, given that identifiability is judged when data is processed? Who is controller and who is processor for the Nancy layer? (Related to question 6.)
19. Where will the ledger, payload store and key store be hosted, and which authorities could compel the host or the custodians to hand over data or keys? Does professional secrecy cover Nancy's case metadata when lawyers are the actors?
20. What breach-notification duties apply to Kamanau and to the Nancy layer, before and after 15 October 2027, and to whom?
21. How can a reporter ask for their promoted record to be removed when Nancy cannot identify them? Is a random withdrawal token passed through the intake tool acceptable?
22. If analysts copy promoted records into a tool such as Uwazi, who is responsible for deleting them there, and does Kamanau accept that those copies fall outside Nancy's shredding?

## Taxonomy v0 (added in Patch 03)
23. Should an incident carry one value per axis, or several? The Emotiv action alleges six harm types at once, and `consent_quality` and `right_affected` look the same. Patches 04 and 05 currently assume one value per axis, so this needs an answer before the record schema is generated.
24. Is `identity_linked` a data layer, or a flag that can apply to any layer? As written it overlaps the other five.
25. Which Spanish terms do the lawyers use for the neurorights (`mental_integrity`, `cognitive_liberty`, `identity_continuity`), for the age threshold of `minor`, and for naming Law 19.628 next to Law 21.719? Seven `TODO(es-legal)` markers in `taxonomy/v0/axes/` list the exact places (extends question 14).
26. Worldcoin's iris scans were offered in exchange for cryptocurrency, and the courts treated consent differently in different cases. Should `consent_quality` have a term for consent given in exchange for an incentive? Is there a specific case behind `coerced_collection`, which currently has no source?
27. `unauthorized_reuse` and `purpose_creep` overlap in the Emotiv action's wording. Keep both, or merge after the three public cases are re-coded in Patch 04?


## Case lifecycle (added in Patch 12; details in [ADR-0008](decisions/ADR-0008-case-lifecycle.md))
28. Is the draft lifecycle table right? Which moves are allowed from each state, may `closed` be left from any state, must a case be `promoted` before a legal route is chosen, and can a closed case be reopened (today a new matter gets a new case id)?
29. Which role may take which step (custodian, lawyer, system)? The ledger records the role as a label and nothing enforces it.
30. How is a case that went to court marked (`litigation_filed`), and how is a missed deadline (`no_response`)? Neither is a ledger event yet.
31. Closing reasons (withdrawn, out of scope, could not proceed) stay in the intake tool. Is that acceptable, or must the ledger record a reason?
32. How long should the intake tool keep a report after it is closed (`tip_timetolive`)? This is a retention decision for the data controller (extends question 6).

## Promotion gate (added in Patch 13; details in [ADR-0009](decisions/ADR-0009-promotion-gate.md))
33. What should each risk flag demand? As drafted, a public matter (RC-1) and a rare combination (SC-3) are *blocked* (an override and a second approver), and a minor (RC-3, which also always needs a real second approver), a small employer (RC-2) and a unique date (RC-5) are *flagged* (a confirmation). Patch 13 step 4 calls the uniqueness check a warning; SC-3 says it needs an override. Should a public matter be overridable at all, given RC-1 says the report is not promoted?
34. Who may promote a record and who may approve one? Roles are labels (ADR-0003), so nothing shows that a second person was involved. Is that enough until Patch 20, or must approval be authenticated (extends question 29)?
35. Which fields make up the quasi-identifier combination, what is *k*, and should the period be compared exactly or generalised to a year? Drafted: period, affected group, context and harm type; *k* = 5 as a placeholder; the period exactly. Patch 18 built the suppression but did not set them: see question 53.
36. The `promoted` entry carries the ledger's second-level time, which can be set beside the intake tool's own logs (threat I3). Should it be recorded at day granularity or coarser, and should promotion happen in batches after a delay (RC-4)? Either needs a change to the ledger format (ADR-0003).
37. Should an override, and the second approver's role, be their own ledger events, so they survive shredding the record? Today they are inside the sealed record and are destroyed with it. A separate event type is a ledger format change.
38. Promoted records may be personal data (question 18) and a reporter cannot ask for one to be removed, because Nancy cannot find it (question 21). Is the random withdrawal token in the data-protection design (section 6) acceptable? It is not built.

## Evidence receipts and anchoring (added in Patch 14; details in [ADR-0010](decisions/ADR-0010-evidence-receipts-and-anchoring.md))
39. **How would a receipt be weighed in a recurso de protección** (sana crítica)? Compare a token from a free authority such as FreeTSA, one from a paid or qualified (eIDAS-style) authority, and an OpenTimestamps proof. Does a lawyer need to explain the method to the court, and would a statement from the person who made the receipt help? **Still open.** Extends question 10; the plain-language guide says so and tells readers to treat a receipt as supporting evidence, not a guarantee.
40. **Which time-stamp authority, if any, should the real ledger use?** A free one is cheap and makes no promise to exist next year; a paid or qualified one costs money and may weigh more in court. Also: does Kamanau object to a third party seeing the requester's internet address, and who should hold the off-site copy of the anchors (a lawyer, a partner organisation)?
41. **The pending time-stamping bill.** The repository note ties Bill 18286 to a time-stamping rule in Law 19.799 (in committee in June 2026). A Cámara de Diputados headline of 24 November 2026 says the Chamber approved a modernisation of the electronic-signature system; the page would not load, so nothing is known about what it contains or whether it is the same bill. What is its status and text, and would it make some authorities, or some receipts, count for more?
42. **Who reads the evidence-receipts guide as a non-technical reader, and who checks the Spanish?** The guide has had neither (Patch 14 acceptance box 3). Which of Kamanau's people, or which of the reporters' representatives, would be a fair test of it?

## Claims-diff feed (added in Patch 16; details in [ADR-0012](decisions/ADR-0012-claims-diff-feed.md))
43. The feed links a change only to a *public* case, never to a ledger case id. Is that right, or is there a case where linking to a ledger case would be safe and wanted?
44. May the feed quote passages of company policies and name the company beside a class such as "softened"? Do lawyers want to review entries, the correction policy, or a company's chance to reply, before publication?
45. Who receives error reports about the feed, at what address, and how soon should they answer?

## Chile regime map (added in Patch 17; details in [ADR-0013](decisions/ADR-0013-regime-map.md))
46. Law 21.855 (the postponement law, published 23 Nov 2026) has no term on the taxonomy's `regime` axis, so no case can cite it. Should the axis get one? That is a taxonomy change (and a new version), not a data edit.
47. Which of Kamanau's lawyers review rows, and does one reviewer suffice? A review is recorded as the role `lawyer` and a date, with no name in the repository. Is that enough for your records, or do you keep the reviewer's identity elsewhere?
48. How should an unreviewed draft reach the reviewers? The draft pages are local files with a banner. Is a file or a pull request the right form for your lawyers?
49. How soon must a reviewed row be checked again? Law 21.855 moved the entry into force ten days before the map was drafted. Options: re-review after a fixed time, or whenever a bill or law named in the map moves. Who watches?
50. Which instruments are missing? The map has no labour law (monitoring at work), criminal procedure (state use), health-data law (the Emotiv record also cites Law 20.120, research consent, which the taxonomy has no term for), or the Sanitary Code. Which belong, and in what order?
51. Where should the published map live, and is the Spanish text to be read by a native legal reader before publication or after? The pages are static files and nothing is hosted.
52. The neurorights bill (Boletín 13.828-19): who reads its status on the Chamber's site, and how often? The site blocks automated access, so the drafter could not verify it.

## Aggregates and gap reports (added in Patch 18; details in [ADR-0014](decisions/ADR-0014-aggregates.md))
53. **What is *k*?** The aggregate tool uses 10 as a conservative placeholder, and the command line can raise it but never lower it. Releases stay drafts until you set the value and record the decision. Is 10 right to start with, and who decides when it may be lowered, if ever? Expect a small dataset to publish almost nothing at any *k*.
54. **Who tries to re-identify records?** Patch 18 step 5 needs an outside person, with a brief ([aggregate-threats.md](security/aggregate-threats.md)). Who would be a fair choice, and what do they get to see?
55. **A series of releases.** Nancy refuses a release that would reveal what an earlier one hides, and a growing series is often refused. What should happen then: a new series with a new threshold and an explanation, a wait until the data has grown a great deal, or a person's override? Who keeps the list of releases already published?
56. **Who may see a draft report, and where do the finished reports go?** Reports are Markdown files. Is that the right form for legislators and regulators, and does a lawyer read the recommendations and the gaps before each one leaves?
57. **Does the report name the public cases?** The appendix lists the three public cases by title, as they are in the repository. Two titles mention a minor's age (not a name). Do you want that in a document for legislators?
58. **Are qualitative findings and consented case studies in scope for Nancy?** The patch says to publish them in place of counts when the data is small. Nancy builds neither; they would go through the promotion gate and a consent record. Who writes them, and what consent do you hold?

## OECD export (added in Patch 19; details in [ADR-0015](decisions/ADR-0015-export.md))
59. **Which public cases are AI incidents?** Only a case someone marks as involving an AI system can be exported. Who decides for each of the three?
60. **Who is the submitter, and who writes and approves each record?** The framework requires a submitter. The description, severity and harm type are judgements about named companies. Does a lawyer read each one before it leaves, and may the writer also approve?
61. **May records about cases involving minors be sent to a global tracker at all?** Two of the three public cases involve a minor (not named).

## Review, release and handover (added in Patch 20; details in [handover](handover.md) and [operations](operations/README.md))
62. **Who commissions and pays for the independent security review**, who does it, and by when? ([brief](security/independent-review.md)) Nancy should hold no real report before it.
63. **Who are the two custodians?** Is two full copies of the KEK, one each, acceptable, or must it be a hardware token or a reviewed threshold scheme? Each custodian is one more person who can be compelled (question 19).
64. **Who is the security contact and the deputy?** Is GitHub's private reporting enough, or should there also be an email address and an encryption key? Are the answer times in [`SECURITY.md`](../SECURITY.md) realistic, and does a lawyer want to add a statement protecting good-faith researchers?
65. **Releasing and archiving:** which repository and whose account hold the DOI, who are the authors, and may each of the three public cases go into an archived dataset that cannot reliably be recalled? Two involve a minor, not named (extends questions 13 and 61).
66. **Are the periods right** for key store backups (30 days), host logs (30 days), the destruction schedule (30 to 90 days) and the lapse of maintenance that starts it (90 days)? (Extends question 15.)
67. **Who at the host is trained, and who owns maintenance** after the fellowship, with what time and money?
68. **Who reads the user guides** before anyone relies on them: someone from each group, a native Spanish reader and, for the reporter guides, a lawyer?
