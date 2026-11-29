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
