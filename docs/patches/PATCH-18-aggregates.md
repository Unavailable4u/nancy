# PATCH 18: Aggregates, suppression and gap reports

**Track:** Year · **Estimate:** 5 days · **Depends on:** 05, 13, 17 · **Branch:** `patch/18-aggregates`

## Goal
Counts by taxonomy value with suppression rules, and a generator for reports to legislators and regulators.

## Fixed decisions
- Suppress any cell below a threshold k (set with Kamanau; start conservative), and suppress complementary cells so subtraction cannot reveal them.
- With small datasets, expect heavy suppression. In that case publish consented case studies and qualitative findings instead of counts. State plainly that the numbers are not representative.
- Public cases (Patch 04) and terms data carry no suppression need; reporter-derived records do.

## Steps
1. Implement `nancy aggregate` with k and complementary suppression; test with synthetic data of different sizes.
2. Add differencing checks: compare successive publications and block releases that would reveal a small cell.
3. Add a report template: findings, method, limits, gaps by regime (Patch 17), recommendations, appendix of public cases.
4. Review the threat model for re-identification again with real distributions in mind.
5. Have an external reviewer try to re-identify records from the published output.

## Acceptance checklist
- [ ] No published cell below k; complementary suppression tested
- [ ] Differencing check blocks risky releases
- [ ] Report states limits plainly
- [ ] Re-identification review done

## Pitfalls
Publishing percentages of tiny counts. They leak just as much.
