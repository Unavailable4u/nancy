// SPDX-License-Identifier: AGPL-3.0-or-later
//! The re-identification risk checklist (Patch 13, `docs/security/data-protection-design.md`
//! section 4).
//!
//! A promoted record is a de-identified record, and a small dataset makes "de-identified" a weak
//! word. Five things can raise a [`Flag`]. Two come from what the recipient attests to, because
//! no taxonomy field can hold them (a public case, a small employer, a public date); one comes
//! from the record's own values (a minor); one comes from comparing the record with the ones
//! already promoted (a rare combination).
//!
//! [`Flag::severity`] is **the** table: it says which flags are only [`Severity::Flagged`] (the
//! recipient confirms the risk was checked) and which are [`Severity::Blocked`] (the record cannot
//! be promoted without a logged override and a second approver). Changing a flag from one to the
//! other is one line in that `match`, and the tests list every flag's severity separately.

use std::fmt;

use serde_json::Value;

use super::form::Form;

/// A reason a record is risky to promote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Flag {
    /// The matter is in a public record, a filing or the press, or the reporter said they will go
    /// public (RC-1). A record that matches or extends the public record confirms who the reporter
    /// is, so the facts should come from the public record and nothing from the report.
    PublicMatter,
    /// Fewer than *k* promoted records, counting this one, share this combination of
    /// quasi-identifying fields (SC-3).
    RareCombination,
    /// The record concerns a minor (RC-3).
    Minor,
    /// The monitoring system is known to run at a small employer or at one workplace (RC-2).
    SmallEmployer,
    /// The event matches a public date: a breach announcement, a policy change, a hearing (RC-5).
    UniqueTiming,
}

/// What a flag demands before a record may be promoted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Severity {
    /// The recipient must confirm, for this flag, that the risk was checked. The confirmation is
    /// recorded.
    Flagged,
    /// The record cannot be promoted without an override, which is recorded, and a second
    /// approver (red line 17).
    Blocked,
}

impl Flag {
    /// Every flag, in the order they are listed.
    pub const ALL: [Flag; 5] = [
        Flag::PublicMatter,
        Flag::RareCombination,
        Flag::Minor,
        Flag::SmallEmployer,
        Flag::UniqueTiming,
    ];

    /// The flag's code: the text used in the form, in the sealed record and in messages.
    pub fn code(self) -> &'static str {
        match self {
            Flag::PublicMatter => "public_matter",
            Flag::RareCombination => "rare_combination",
            Flag::Minor => "minor",
            Flag::SmallEmployer => "small_employer",
            Flag::UniqueTiming => "unique_timing",
        }
    }

    pub fn from_code(text: &str) -> Option<Flag> {
        Flag::ALL.into_iter().find(|flag| flag.code() == text)
    }

    /// **The severity table.** Draft: it follows the data-protection design (RC-1 says do not
    /// promote, SC-3 says an override and a second approver, RC-2, RC-3 and RC-5 say flag), and
    /// Kamanau has not confirmed it (ADR-0009, open question 33).
    pub fn severity(self) -> Severity {
        match self {
            Flag::PublicMatter | Flag::RareCombination => Severity::Blocked,
            Flag::Minor | Flag::SmallEmployer | Flag::UniqueTiming => Severity::Flagged,
        }
    }

    /// Whether the flag needs a real second approver: no "no second person available" exception.
    /// Every blocked flag does, and so does a minor (RC-3: "always need a second approver").
    pub fn requires_second_approver(self) -> bool {
        self.severity() == Severity::Blocked || self == Flag::Minor
    }

    /// The rule in the data-protection design that this flag comes from.
    pub fn rule(self) -> &'static str {
        match self {
            Flag::PublicMatter => "RC-1",
            Flag::RareCombination => "SC-3",
            Flag::Minor => "RC-3",
            Flag::SmallEmployer => "RC-2",
            Flag::UniqueTiming => "RC-5",
        }
    }

    /// One line saying what the flag means. No record content.
    pub fn describe(self) -> &'static str {
        match self {
            Flag::PublicMatter => {
                "the matter is public or may become public; code it from public sources instead"
            }
            Flag::RareCombination => "too few promoted records share this combination of values",
            Flag::Minor => "the record is about a minor",
            Flag::SmallEmployer => "a small employer or a single workplace may be identifiable",
            Flag::UniqueTiming => "the timing matches a public date",
        }
    }
}

impl fmt::Display for Flag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.code())
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Severity::Flagged => "flagged",
            Severity::Blocked => "blocked",
        })
    }
}

/// The threshold *k* of the uniqueness check, **a placeholder**. Patch 18 chooses the real value
/// with Kamanau; until then this one is deliberately cautious. It is a constant and not a command
/// line option: a flag anyone could lower, with no second approver, would be a way round the check.
/// The value used is written into every promoted record.
pub const K_PLACEHOLDER: u32 = 5;

/// The record fields whose combination is compared: the quasi-identifiers (SC-3).
///
/// The design lists product, harm type, region, period, reporter group, employer-size band and age
/// band. The incident schema has no product, region, employer-size or age field, so what is left
/// is the period, the reporter group (`affected_group`, which includes `minor`), the setting
/// (`context`, the nearest the schema has to a sector) and the harm type. A proposal: Kamanau and
/// Patch 18 decide the real list. More fields make groups smaller and flag more, never less.
pub const QUASI_IDENTIFIERS: [&str; 4] =
    ["occurred_period", "affected_group", "context", "harm_type"];

/// A record's values for the [`QUASI_IDENTIFIERS`], as a value two records can be compared by.
/// The period is compared exactly as recorded: "2026" and "2026-03" are different combinations,
/// which can only make groups smaller and flag more.
#[derive(Clone, PartialEq, Eq)]
pub struct Combination {
    period: String,
    affected_group: Vec<String>,
    context: Vec<String>,
    harm_type: Vec<String>,
}

// Not derived: the values are record content.
impl fmt::Debug for Combination {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Combination(..)")
    }
}

impl Combination {
    /// The combination of a form that has already been validated.
    pub fn of_form(form: &Form) -> Combination {
        Combination {
            period: form.occurred_period.clone(),
            affected_group: sorted(form.terms("affected_group")),
            context: sorted(form.terms("context")),
            harm_type: sorted(form.terms("harm_type")),
        }
    }

    /// The combination of a stored record, or `None` if it does not have the fields (it is then
    /// not counted, which can only add flags).
    pub fn of_record(record: &Value) -> Option<Combination> {
        let object = record.as_object()?;
        let list = |name: &str| -> Option<Vec<String>> {
            let items = object.get(name)?.as_array()?;
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                out.push(item.as_str()?.to_string());
            }
            out.sort_unstable();
            Some(out)
        };
        Some(Combination {
            period: object.get("occurred_period")?.as_str()?.to_string(),
            affected_group: list("affected_group")?,
            context: list("context")?,
            harm_type: list("harm_type")?,
        })
    }
}

fn sorted(terms: &[String]) -> Vec<String> {
    let mut out = terms.to_vec();
    out.sort_unstable();
    out
}

/// What the checklist found for one candidate record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Assessment {
    /// The flags raised, in [`Flag::ALL`] order.
    pub flags: Vec<Flag>,
    /// The threshold used.
    pub k: u32,
    /// How many promoted records share the candidate's combination, **counting the candidate**.
    pub group_size: u64,
    /// How many earlier promoted records were compared.
    pub compared: usize,
    /// How many earlier promoted entries could not be read (shredded ones are not among them) and
    /// were therefore not compared. Not counting a record can only make a group smaller and add a
    /// flag, never remove one.
    pub unreadable: usize,
}

impl Assessment {
    pub fn has(&self, flag: Flag) -> bool {
        self.flags.contains(&flag)
    }
}

/// The flags that follow from the record's own values and the recipient's answers. They do not
/// depend on any other record, so the audit can recompute them from a stored record.
pub fn derived_flags(
    affected_group: &[String],
    consent_quality: &[String],
    checklist: super::form::Checklist,
) -> Vec<Flag> {
    let mut flags = Vec::new();
    if checklist.public_matter {
        flags.push(Flag::PublicMatter);
    }
    // `guardian_consent_missing` only arises for a minor, so it counts the same as `minor`.
    let minor = affected_group.iter().any(|term| term == "minor")
        || consent_quality
            .iter()
            .any(|term| term == "guardian_consent_missing");
    if minor {
        flags.push(Flag::Minor);
    }
    if checklist.small_employer {
        flags.push(Flag::SmallEmployer);
    }
    if checklist.unique_public_timing {
        flags.push(Flag::UniqueTiming);
    }
    flags
}

/// Run the checklist on a validated form against the combinations of the records already
/// promoted. `unreadable` is how many earlier entries could not be read.
pub fn assess(form: &Form, earlier: &[Combination], unreadable: usize, k: u32) -> Assessment {
    let mine = Combination::of_form(form);
    let sharing = earlier.iter().filter(|other| **other == mine).count() as u64;
    let group_size = sharing + 1;

    let mut flags = derived_flags(
        form.terms("affected_group"),
        form.terms("consent_quality"),
        form.checklist,
    );
    if group_size < u64::from(k) {
        flags.push(Flag::RareCombination);
    }
    flags.sort_unstable();
    Assessment {
        flags,
        k,
        group_size,
        compared: earlier.len(),
        unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every flag's severity, written out separately from the `match` in `Flag::severity`, so a
    /// change to either one without the other fails a test.
    const SEVERITIES: &[(&str, &str)] = &[
        ("public_matter", "blocked"),
        ("rare_combination", "blocked"),
        ("minor", "flagged"),
        ("small_employer", "flagged"),
        ("unique_timing", "flagged"),
    ];

    #[test]
    fn every_flag_has_exactly_the_severity_the_written_table_says() {
        assert_eq!(SEVERITIES.len(), Flag::ALL.len());
        for flag in Flag::ALL {
            let want = SEVERITIES
                .iter()
                .find(|(code, _)| *code == flag.code())
                .unwrap_or_else(|| panic!("{flag} is not in the table"))
                .1;
            assert_eq!(flag.severity().to_string(), want, "{flag}");
        }
    }

    #[test]
    fn codes_round_trip_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for flag in Flag::ALL {
            assert_eq!(Flag::from_code(flag.code()), Some(flag));
            assert!(seen.insert(flag.code()), "{flag} repeats");
            assert!(!flag.describe().is_empty());
            assert!(flag.rule().starts_with("RC-") || flag.rule().starts_with("SC-"));
        }
        assert_eq!(Flag::from_code("nonsense"), None);
        assert_eq!(Flag::from_code("Minor"), None, "codes are lower case");
    }

    #[test]
    fn only_minors_and_blocked_flags_need_a_real_second_approver() {
        for flag in Flag::ALL {
            let want = matches!(
                flag,
                Flag::PublicMatter | Flag::RareCombination | Flag::Minor
            );
            assert_eq!(flag.requires_second_approver(), want, "{flag}");
        }
    }

    #[test]
    fn flags_are_listed_in_one_fixed_order() {
        let mut sorted_all = Flag::ALL;
        sorted_all.sort_unstable();
        assert_eq!(sorted_all, Flag::ALL);
    }

    #[test]
    fn a_stored_record_that_lacks_a_field_has_no_combination() {
        let good = serde_json::json!({
            "occurred_period": "2026-03",
            "affected_group": ["worker"],
            "context": ["workplace"],
            "harm_type": ["surveillance", "purpose_creep"]
        });
        assert!(Combination::of_record(&good).is_some());
        for broken in [
            serde_json::json!(null),
            serde_json::json!({"occurred_period": "2026"}),
            serde_json::json!({
                "occurred_period": 2026,
                "affected_group": [], "context": [], "harm_type": []
            }),
            serde_json::json!({
                "occurred_period": "2026",
                "affected_group": [1], "context": [], "harm_type": []
            }),
        ] {
            assert!(Combination::of_record(&broken).is_none());
        }
    }

    #[test]
    fn the_order_of_values_does_not_change_a_combination() {
        let a = serde_json::json!({
            "occurred_period": "2026", "affected_group": ["worker", "minor"],
            "context": [], "harm_type": ["surveillance", "purpose_creep"]
        });
        let b = serde_json::json!({
            "occurred_period": "2026", "affected_group": ["minor", "worker"],
            "context": [], "harm_type": ["purpose_creep", "surveillance"]
        });
        assert_eq!(Combination::of_record(&a), Combination::of_record(&b));
    }

    // Not a decision: Patch 18 sets it with Kamanau. It must at least not disable the check, and
    // the compiler holds it to that.
    const _: () = assert!(K_PLACEHOLDER >= 2);
}
