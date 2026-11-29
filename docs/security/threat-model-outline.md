# Threat model outline (fill in during Patch 02)

## 1. Scope and assets
List what we protect: reporter identity, report content, evidence files, case ledger integrity, keys, public claims' accuracy, Kamanau's litigation strategy.

## 2. Actors
- Reporters (three proposed groups)
- Kamanau staff and lawyers (legitimate, but accounts can be compromised)
- Nancy maintainers
- Reported companies (may try to identify reporters, discredit data, or force disclosure)
- Opportunistic attackers
- State or legal compulsion (subpoena or court order)

## 3. Trust boundaries
Copy from `docs/02-architecture.md`, then refine.

## 4. Threats (use STRIDE as a prompt list)
For each: threat, who, impact, likelihood, mitigation, residual risk, test or review step.
- Spoofing: fake attestations, forged signatures, fake reporters flooding the system.
- Tampering: altering ledger entries, truncating the log, editing taxonomy history.
- Repudiation: a company denies sending an attestation; staff deny approving a promotion.
- Information disclosure: re-identification from small counts, metadata in logs, key leakage, backups holding shredded data.
- Denial of service: flooding intake, deleting the ledger.
- Elevation of privilege: a recipient role used to export more than intended.

## 5. Re-identification risk
Small datasets and rare cases (a single named litigant) make anonymisation weak. Describe rules for when a record must not be promoted or published.

## 6. Legal compulsion
What happens if a court orders disclosure? What can we truthfully say we do not hold?

## 7. Our own incident response
Who is told, within what time, what is published.

## 8. Open risks and owners
