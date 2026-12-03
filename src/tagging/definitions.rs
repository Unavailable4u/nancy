// SPDX-License-Identifier: AGPL-3.0-or-later
//! The clause tag definitions in `taxonomy/v0/clause_tags.yaml` (Patch 15, step 2).
//!
//! Patch 11 put eight tag ids in that file so the Science crosswalk had something to map from. This
//! module reads the full definitions that Patch 15 added to the same file, and refuses anything
//! incomplete: a tag needs a label, a definition and a boundary in both languages, and at least
//! two positive and two negative examples in both languages. Nothing else in the pipeline runs on a
//! definitions file that does not pass, because a model or a reviewer working from half a
//! definition produces tags nobody can compare.
//!
//! The SHA-256 of the file's bytes is recorded with every run and every published tag, so a tag can
//! be traced to the exact wording it was made under.

use std::path::Path;

use serde::Deserialize;

use super::text::sha256_hex;
use super::Language;
use crate::taxonomy::model::{Bilingual, EsReview};
use crate::taxonomy::validate::is_snake_case;

/// The file in the taxonomy folder that holds the definitions.
pub const FILE: &str = "clause_tags.yaml";

/// How many positive and how many negative examples every tag needs.
pub const MIN_EXAMPLES: usize = 2;

const MAX_FILE_BYTES: usize = 1024 * 1024;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    status: Option<String>,
    #[serde(default)]
    tags: Vec<RawTag>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawTag {
    id: Option<String>,
    description: Option<String>,
    label: Option<Bilingual>,
    definition: Option<Bilingual>,
    boundary: Option<Bilingual>,
    #[serde(default)]
    positive_examples: Vec<Bilingual>,
    #[serde(default)]
    negative_examples: Vec<Bilingual>,
    es_review: Option<EsReview>,
}

/// A piece of text in both languages. Neither is empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub en: String,
    pub es: String,
}

impl Text {
    pub fn in_language(&self, language: Language) -> &str {
        match language {
            Language::En => &self.en,
            Language::Es => &self.es,
        }
    }
}

/// One clause tag, complete.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub id: String,
    /// The one-line English description Patch 11 kept for the crosswalk.
    pub description: String,
    pub label: Text,
    pub definition: Text,
    pub boundary: Text,
    pub positive: Vec<Text>,
    pub negative: Vec<Text>,
    pub es_review: EsReview,
}

/// The whole set, checked.
#[derive(Debug, Clone)]
pub struct Definitions {
    pub tags: Vec<Tag>,
    /// `provisional` or `final`.
    pub status: String,
    /// SHA-256 of the file's bytes.
    pub sha256: String,
}

fn blank(value: Option<&String>) -> bool {
    value.is_none_or(|v| v.trim().is_empty())
}

fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or("").to_string()
}

fn both(
    value: &Option<Bilingual>,
    location: &str,
    field: &str,
    issues: &mut Vec<String>,
) -> Option<Text> {
    let Some(bilingual) = value else {
        issues.push(format!("{location}: {field} is missing"));
        return None;
    };
    let mut ok = true;
    for (language, text) in [("en", &bilingual.en), ("es", &bilingual.es)] {
        if blank(text.as_ref()) {
            issues.push(format!(
                "{location}: {field}.{language} is missing or empty"
            ));
            ok = false;
        } else if text.as_deref().is_some_and(|t| t.contains("{{")) {
            issues.push(format!(
                "{location}: {field}.{language} contains `{{{{`, which the prompt template uses for its own placeholders"
            ));
            ok = false;
        }
    }
    ok.then(|| Text {
        en: bilingual.en.clone().unwrap_or_default(),
        es: bilingual.es.clone().unwrap_or_default(),
    })
}

fn examples(
    values: &[Bilingual],
    location: &str,
    field: &str,
    issues: &mut Vec<String>,
) -> Vec<Text> {
    if values.len() < MIN_EXAMPLES {
        issues.push(format!(
            "{location}: {field} has {} entries; at least {MIN_EXAMPLES} are needed",
            values.len()
        ));
    }
    let mut out = Vec::new();
    for (index, value) in values.iter().enumerate() {
        let here = format!("{location}, {field} #{}", index + 1);
        if let Some(text) = both(&Some(value.clone()), &here, "text", issues) {
            out.push(text);
        }
    }
    out
}

impl Definitions {
    /// Read and check `<taxonomy>/clause_tags.yaml`. Every problem is returned, not only the first.
    pub fn load(taxonomy: &Path) -> Result<Definitions, Vec<String>> {
        let path = taxonomy.join(FILE);
        let raw = crate::receipt::read_limited(&path, MAX_FILE_BYTES)
            .map_err(|err| vec![format!("{FILE}: cannot read {}: {err}", path.display())])?;
        let sha256 = sha256_hex(&raw);
        let text = String::from_utf8(raw).map_err(|_| vec![format!("{FILE}: not valid UTF-8")])?;
        let file: RawFile = serde_saphyr::from_str(&text)
            .map_err(|err| vec![format!("{FILE}: {}", first_line(&err.to_string()))])?;

        let mut issues = Vec::new();
        let status = match file.status.as_deref() {
            Some(s @ ("provisional" | "final")) => s.to_string(),
            _ => {
                issues.push(format!("{FILE}: status must be `provisional` or `final`"));
                String::new()
            }
        };
        if file.tags.is_empty() {
            issues.push(format!("{FILE}: no tags"));
        }

        let mut tags = Vec::new();
        let mut seen = std::collections::BTreeSet::new();
        for (index, raw_tag) in file.tags.iter().enumerate() {
            let id = raw_tag.id.clone().unwrap_or_default();
            let location = if id.is_empty() {
                format!("{FILE}#{}", index + 1)
            } else {
                format!("{FILE}#{} ({id})", index + 1)
            };
            let before = issues.len();
            if !is_snake_case(&id) {
                issues.push(format!("{location}: id is missing or not snake_case"));
            } else if !seen.insert(id.clone()) {
                issues.push(format!("{location}: duplicate id"));
            }
            if blank(raw_tag.description.as_ref()) {
                issues.push(format!("{location}: description is missing or empty"));
            }
            let label = both(&raw_tag.label, &location, "label", &mut issues);
            let definition = both(&raw_tag.definition, &location, "definition", &mut issues);
            let boundary = both(&raw_tag.boundary, &location, "boundary", &mut issues);
            let positive = examples(
                &raw_tag.positive_examples,
                &location,
                "positive_examples",
                &mut issues,
            );
            let negative = examples(
                &raw_tag.negative_examples,
                &location,
                "negative_examples",
                &mut issues,
            );
            if raw_tag.es_review.is_none() {
                issues.push(format!("{location}: es_review is missing"));
            }
            if issues.len() == before {
                if let (Some(label), Some(definition), Some(boundary), Some(es_review)) =
                    (label, definition, boundary, raw_tag.es_review)
                {
                    tags.push(Tag {
                        id,
                        description: raw_tag.description.clone().unwrap_or_default(),
                        label,
                        definition,
                        boundary,
                        positive,
                        negative,
                        es_review,
                    });
                }
            }
        }
        if issues.is_empty() {
            Ok(Definitions {
                tags,
                status,
                sha256,
            })
        } else {
            Err(issues)
        }
    }

    pub fn has(&self, id: &str) -> bool {
        self.tags.iter().any(|tag| tag.id == id)
    }

    pub fn ids(&self) -> Vec<&str> {
        self.tags.iter().map(|tag| tag.id.as_str()).collect()
    }

    /// How many tags have Spanish text a native reviewer has not signed off.
    pub fn spanish_pending(&self) -> usize {
        self.tags
            .iter()
            .filter(|tag| tag.es_review == EsReview::Pending)
            .count()
    }

    /// Has a native reviewer signed off the Spanish text of every tag?
    pub fn spanish_reviewed(&self) -> bool {
        self.spanish_pending() == 0
    }

    /// The definitions as text for the prompt, with the content in `language`.
    pub fn render(&self, language: Language) -> String {
        let mut out = String::new();
        for tag in &self.tags {
            out.push_str(&format!(
                "- {} ({}): {}\n",
                tag.id,
                tag.label.in_language(language),
                tag.definition.in_language(language)
            ));
            out.push_str(&format!(
                "  Boundary: {}\n",
                tag.boundary.in_language(language)
            ));
            let quote = |list: &[Text]| {
                list.iter()
                    .map(|text| format!("\"{}\"", text.in_language(language)))
                    .collect::<Vec<_>>()
                    .join(" ; ")
            };
            out.push_str(&format!("  Tag: {}\n", quote(&tag.positive)));
            out.push_str(&format!("  Do not tag: {}\n", quote(&tag.negative)));
            out.push('\n');
        }
        out.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn complete(id: &str) -> String {
        format!(
            r#"  - id: {id}
    description: "A tag."
    label: {{ en: "Tag", es: "Etiqueta" }}
    definition: {{ en: "Means a thing.", es: "Significa una cosa." }}
    boundary: {{ en: "Stops here.", es: "Termina aquí." }}
    positive_examples:
      - {{ en: "Yes one.", es: "Sí uno." }}
      - {{ en: "Yes two.", es: "Sí dos." }}
    negative_examples:
      - {{ en: "No one.", es: "No uno." }}
      - {{ en: "No two.", es: "No dos." }}
    es_review: pending
"#
        )
    }

    fn load(body: &str) -> Result<Definitions, Vec<String>> {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(FILE), body).unwrap();
        Definitions::load(dir.path())
    }

    #[test]
    fn a_complete_file_loads_and_is_hashed() {
        let body = format!(
            "status: provisional\ntags:\n{}{}",
            complete("alpha"),
            complete("beta")
        );
        let defs = load(&body).unwrap();
        assert_eq!(defs.ids(), ["alpha", "beta"]);
        assert!(defs.has("alpha") && !defs.has("gamma"));
        assert_eq!(defs.sha256, sha256_hex(body.as_bytes()));
        assert_eq!(defs.spanish_pending(), 2);
        assert!(!defs.spanish_reviewed());
    }

    #[test]
    fn every_missing_piece_is_reported_not_only_the_first() {
        let body = "status: provisional\ntags:\n  - id: alpha\n    description: \"A tag.\"\n    label: { en: \"Tag\" }\n    positive_examples:\n      - { en: \"Only one.\", es: \"\" }\n";
        let issues = load(body).unwrap_err();
        let all = issues.join("\n");
        for expected in [
            "label.es is missing or empty",
            "definition is missing",
            "boundary is missing",
            "positive_examples has 1 entries",
            "positive_examples #1: text.es is missing or empty",
            "negative_examples has 0 entries",
            "es_review is missing",
        ] {
            assert!(all.contains(expected), "no `{expected}` in:\n{all}");
        }
    }

    #[test]
    fn duplicate_and_malformed_ids_are_refused() {
        let body = format!(
            "status: provisional\ntags:\n{}{}{}",
            complete("alpha"),
            complete("alpha"),
            complete("Not-Snake")
        );
        let all = load(&body).unwrap_err().join("\n");
        assert!(all.contains("duplicate id"), "{all}");
        assert!(all.contains("not snake_case"), "{all}");
    }

    #[test]
    fn a_placeholder_cannot_be_smuggled_into_the_prompt_through_a_definition() {
        let body = format!(
            "status: provisional\ntags:\n{}",
            complete("alpha").replace("Means a thing.", "Means {{TEXT}}.")
        );
        let all = load(&body).unwrap_err().join("\n");
        assert!(all.contains("placeholders"), "{all}");
    }

    #[test]
    fn an_unknown_key_or_a_bad_status_is_refused() {
        assert!(load("status: provisional\ntags:\n  - id: alpha\n    colour: red\n").is_err());
        assert!(
            load(&format!("status: draft\ntags:\n{}", complete("alpha")))
                .unwrap_err()
                .join("\n")
                .contains("status must be")
        );
    }

    #[test]
    fn the_prompt_text_carries_the_definition_in_the_chosen_language() {
        let defs = load(&format!("status: final\ntags:\n{}", complete("alpha"))).unwrap();
        let en = defs.render(Language::En);
        let es = defs.render(Language::Es);
        assert!(en.contains("- alpha (Tag): Means a thing."), "{en}");
        assert!(en.contains("Do not tag: \"No one.\" ; \"No two.\""), "{en}");
        assert!(
            es.contains("- alpha (Etiqueta): Significa una cosa."),
            "{es}"
        );
    }

    #[test]
    fn the_shipped_definitions_are_complete() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("taxonomy/v0");
        let defs =
            Definitions::load(&root).unwrap_or_else(|issues| panic!("{}", issues.join("\n")));
        assert_eq!(defs.tags.len(), 8);
    }
}
