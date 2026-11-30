// SPDX-License-Identifier: AGPL-3.0-or-later
//! The taxonomy compiler behind `nancy taxonomy build`.
//!
//! The taxonomy under `taxonomy/v0/` is the only input. Four kinds of output come from it, in
//! priority order:
//!
//! 1. **Incident record JSON Schema** ([`incident_schema`]): the de-identified, Nancy-side record.
//!    One property per axis (a list of term ids), plus `taxonomy_version`, `record_id` and
//!    `occurred_period`. It has no free-text property and rejects unknown properties, so nothing
//!    that could hold a name or a contact fits in it (red lines 1 and 10).
//! 2. **Human-readable docs** ([`render_docs`]): one Markdown file per language.
//! 3. **Uwazi thesaurus CSVs** ([`uwazi_csv`]): one per axis, in the format Uwazi's importer reads.
//! 4. **GlobaLeaks questionnaire JSON** ([`globaleaks_questionnaire`]): experimental. One step per
//!    axis, plus one step with the free-text field the intake tool already provides.
//!
//! Builds are deterministic: the same taxonomy gives the same bytes. JSON keys are sorted, lists
//! keep the order of the taxonomy files, and nothing in an output depends on the clock, the
//! machine or the path. Generated files are never edited by hand.
//!
//! Intake-facing outputs (schema, Uwazi, GlobaLeaks) list **active** terms only: a deprecated term
//! stays in the taxonomy and in the docs, but a new record cannot use it.

use std::collections::BTreeMap;
use std::error::Error;
use std::fmt::{self, Write as _};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::loader::{load_dir, LoadedAxis};
use super::model::{Bilingual, EsReview, Status};
use super::validate::{validate_path, ES_LEGAL_TODO};
use super::Issue;

/// Output paths, relative to the output directory. Always written with `/`.
pub const SCHEMA_PATH: &str = "schema/incident.schema.json";
pub const DOCS_EN_PATH: &str = "docs/taxonomy.en.md";
pub const DOCS_ES_PATH: &str = "docs/taxonomy.es.md";
pub const UWAZI_README_PATH: &str = "uwazi/README.md";
pub const GLOBALEAKS_PATH: &str = "globaleaks/questionnaire.json";
pub const GLOBALEAKS_README_PATH: &str = "globaleaks/README.md";

/// Properties of the incident record that are not axes. An axis cannot use one of these ids.
pub const FIXED_FIELDS: [&str; 3] = ["taxonomy_version", "record_id", "occurred_period"];

/// `record_id`: a random UUID, version 4. The schema can check the shape, not the randomness.
pub const RECORD_ID_PATTERN: &str =
    "^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$";

/// `occurred_period`: a year or a year and month, never a day (data-protection design, RC-4).
pub const OCCURRED_PERIOD_PATTERN: &str = "^(19|20)[0-9]{2}(-(0[1-9]|1[0-2]))?$";

/// Values Uwazi's CSV importer throws away as empty (compared here without regard to case).
const UWAZI_EMPTY_VALUES: [&str; 3] = ["null", "undefined", "n/a"];

// ------------------------------------------------------------------ languages

/// A language the taxonomy is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Language {
    En,
    Es,
}

impl Language {
    pub const ALL: [Language; 2] = [Language::En, Language::Es];

    /// The two-letter code used in the YAML files and in file names.
    pub fn code(self) -> &'static str {
        match self {
            Language::En => "en",
            Language::Es => "es",
        }
    }

    /// The name Uwazi expects in the first row of a thesaurus CSV.
    pub fn uwazi_name(self) -> &'static str {
        match self {
            Language::En => "English",
            Language::Es => "Spanish",
        }
    }

    /// Read a language code. Anything but `en` or `es` is an error, never a silent fallback.
    pub fn from_code(code: &str) -> Result<Self, BuildError> {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" => Ok(Language::En),
            "es" => Ok(Language::Es),
            _ => Err(BuildError::UnknownLanguage(code.to_string())),
        }
    }
}

// --------------------------------------------------------------------- errors

/// Why a build failed.
#[derive(Debug)]
pub enum BuildError {
    /// The taxonomy does not pass `nancy taxonomy validate`. Nothing is built from it.
    InvalidTaxonomy(Vec<Issue>),
    /// The taxonomy is valid but cannot be compiled into every output (see [`check_rules`]).
    Unbuildable(Vec<Issue>),
    /// A language code other than `en` or `es`.
    UnknownLanguage(String),
    /// A file or folder could not be written.
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
}

impl fmt::Display for BuildError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BuildError::InvalidTaxonomy(issues) => {
                write!(
                    f,
                    "the taxonomy has {} problem(s); run `nancy taxonomy validate`",
                    issues.len()
                )
            }
            BuildError::Unbuildable(issues) => {
                write!(
                    f,
                    "the taxonomy cannot be compiled: {} problem(s)",
                    issues.len()
                )
            }
            BuildError::UnknownLanguage(code) => {
                write!(f, "unknown language `{code}` (supported: en, es)")
            }
            BuildError::Io { path, source } => {
                write!(f, "cannot write {}: {source}", path.display())
            }
        }
    }
}

impl Error for BuildError {}

impl BuildError {
    /// The individual problems, for errors that carry a list.
    pub fn issues(&self) -> &[Issue] {
        match self {
            BuildError::InvalidTaxonomy(issues) | BuildError::Unbuildable(issues) => issues,
            _ => &[],
        }
    }
}

// ------------------------------------------------------------- compiled model

/// Text in both languages. Whitespace is collapsed so that a folded YAML string and its
/// single-line twin give the same output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Text {
    pub en: String,
    pub es: String,
}

impl Text {
    pub fn get(&self, language: Language) -> &str {
        match language {
            Language::En => &self.en,
            Language::Es => &self.es,
        }
    }

    fn json(&self) -> Value {
        json!({ "en": self.en, "es": self.es })
    }
}

#[derive(Debug, Clone)]
pub struct CompiledTerm {
    pub id: String,
    pub label: Text,
    pub definition: Text,
    pub status: Status,
    pub es_review: EsReview,
    pub deprecated: bool,
    pub replaced_by: Option<String>,
}

#[derive(Debug, Clone)]
pub struct CompiledAxis {
    pub id: String,
    pub label: Text,
    pub description: Text,
    pub es_review: EsReview,
    pub terms: Vec<CompiledTerm>,
}

impl CompiledAxis {
    /// The terms a new record may use, in file order.
    pub fn active_terms(&self) -> impl Iterator<Item = &CompiledTerm> {
        self.terms.iter().filter(|term| !term.deprecated)
    }
}

/// A validated taxonomy with every required value present. Axes are in file-name order.
#[derive(Debug, Clone)]
pub struct CompiledTaxonomy {
    pub version: String,
    pub axes: Vec<CompiledAxis>,
}

fn collapse(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_of(value: Option<&Bilingual>, what: &str) -> Result<Text, String> {
    let value = value.ok_or_else(|| format!("{what} is missing"))?;
    let side = |text: &Option<String>, language: &str| {
        text.as_deref()
            .map(collapse)
            .ok_or_else(|| format!("{language} {what} is missing"))
    };
    Ok(Text {
        en: side(&value.en, "English")?,
        es: side(&value.es, "Spanish")?,
    })
}

fn convert_axis(loaded: &LoadedAxis) -> Result<CompiledAxis, (String, String)> {
    let axis = &loaded.axis;
    let id = axis
        .id
        .clone()
        .ok_or_else(|| (loaded.file_name.clone(), "missing id".to_string()))?;
    let at = |message: String| (id.clone(), message);
    let mut terms = Vec::with_capacity(axis.terms.len());
    for term in &axis.terms {
        let term_id = term
            .id
            .clone()
            .ok_or_else(|| at("a term has no id".to_string()))?;
        let at_term = |message: String| (format!("{id}.{term_id}"), message);
        terms.push(CompiledTerm {
            label: text_of(term.label.as_ref(), "label").map_err(at_term)?,
            definition: text_of(term.definition.as_ref(), "definition").map_err(at_term)?,
            status: term
                .status
                .ok_or_else(|| at_term("status is missing".to_string()))?,
            es_review: term
                .es_review
                .ok_or_else(|| at_term("es_review is missing".to_string()))?,
            deprecated: term.deprecated,
            replaced_by: term.replaced_by.clone(),
            id: term_id,
        });
    }
    Ok(CompiledAxis {
        label: text_of(axis.label.as_ref(), "label").map_err(at)?,
        description: text_of(axis.description.as_ref(), "description").map_err(at)?,
        es_review: axis
            .es_review
            .ok_or_else(|| at("es_review is missing".to_string()))?,
        terms,
        id,
    })
}

/// Read and validate the taxonomy at `root`, and check the compiler's own rules.
///
/// A taxonomy that does not pass `nancy taxonomy validate` is refused. The check is repeated
/// here rather than trusted, so no output can come from a taxonomy the validator would reject.
pub fn compile(root: &Path) -> Result<CompiledTaxonomy, BuildError> {
    let report = validate_path(root);
    if !report.is_ok() {
        return Err(BuildError::InvalidTaxonomy(report.issues));
    }
    let loaded = load_dir(root);
    if !loaded.issues.is_empty() {
        return Err(BuildError::InvalidTaxonomy(loaded.issues));
    }
    let Some(version) = loaded.version.clone() else {
        return Err(BuildError::InvalidTaxonomy(vec![Issue::new(
            "VERSION",
            "cannot read file",
        )]));
    };

    let mut problems = Vec::new();
    let mut axes = Vec::with_capacity(loaded.axes.len());
    for axis in &loaded.axes {
        match convert_axis(axis) {
            Ok(axis) => axes.push(axis),
            Err((location, message)) => problems.push(Issue::new(location, message)),
        }
    }
    problems.extend(check_rules(&axes));
    if !problems.is_empty() {
        return Err(BuildError::Unbuildable(problems));
    }
    Ok(CompiledTaxonomy { version, axes })
}

/// Rules the validator does not enforce but the outputs depend on.
///
/// * An axis id may not collide with a fixed field of the incident record.
/// * An axis needs at least one active term, or nothing could be selected.
/// * Text an intake tool shows (axis label and description, term labels) carries no
///   `TODO(es-legal)` marker.
/// * Active term labels are unique within an axis, ignoring case: Uwazi merges values that match
///   ignoring case, and two identical options would be indistinguishable in GlobaLeaks.
/// * A label does not start with a hyphen (Uwazi reads that as a nested value) and is not
///   `null`, `undefined` or `N/A` (Uwazi drops those as empty).
pub fn check_rules(axes: &[CompiledAxis]) -> Vec<Issue> {
    let mut issues = Vec::new();
    for axis in axes {
        if FIXED_FIELDS.contains(&axis.id.as_str()) {
            issues.push(Issue::new(
                &axis.id,
                format!(
                    "axis id `{}` is a fixed field of the incident record; rename the axis",
                    axis.id
                ),
            ));
        }
        if axis.active_terms().next().is_none() {
            issues.push(Issue::new(
                &axis.id,
                "no active terms: every term is deprecated, so nothing could be selected",
            ));
        }
        for language in Language::ALL {
            for (what, text) in [
                ("label", axis.label.get(language)),
                ("description", axis.description.get(language)),
            ] {
                if text.contains(ES_LEGAL_TODO) {
                    issues.push(Issue::new(
                        &axis.id,
                        format!(
                            "{} {what} contains {ES_LEGAL_TODO}, and intake tools would show it",
                            language.code()
                        ),
                    ));
                }
            }
        }

        let mut seen: BTreeMap<(Language, String), &str> = BTreeMap::new();
        for term in axis.active_terms() {
            let location = format!("{}.{}", axis.id, term.id);
            for language in Language::ALL {
                let label = term.label.get(language);
                let code = language.code();
                if label.contains(ES_LEGAL_TODO) {
                    issues.push(Issue::new(
                        &location,
                        format!(
                            "{code} label contains {ES_LEGAL_TODO}, and intake tools would show it"
                        ),
                    ));
                }
                if label.starts_with('-') {
                    issues.push(Issue::new(
                        &location,
                        format!("{code} label starts with a hyphen, which Uwazi reads as a nested value"),
                    ));
                }
                if UWAZI_EMPTY_VALUES
                    .iter()
                    .any(|empty| label.eq_ignore_ascii_case(empty))
                {
                    issues.push(Issue::new(
                        &location,
                        format!("{code} label `{label}` is dropped by Uwazi as an empty value"),
                    ));
                }
                if let Some(first) = seen.insert((language, label.to_lowercase()), &term.id) {
                    issues.push(Issue::new(
                        &location,
                        format!(
                            "{code} label `{label}` is already used by `{}.{first}` (labels must \
                             differ within an axis, ignoring case)",
                            axis.id
                        ),
                    ));
                }
            }
        }
    }
    issues
}

// ----------------------------------------------------------------- JSON output

/// Rebuild `value` with every object's keys in sorted order, whatever the `serde_json` features.
fn sort_keys(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = Map::new();
            for (key, entry) in entries {
                sorted.insert(key, sort_keys(entry));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.into_iter().map(sort_keys).collect()),
        other => other,
    }
}

/// Two-space indented JSON with sorted keys and one trailing newline.
pub fn render_json(value: Value) -> String {
    format!("{:#}\n", sort_keys(value))
}

// ------------------------------------------------------------- 1. JSON Schema

/// The JSON Schema (draft 2020-12) of a de-identified incident record.
///
/// What it deliberately lacks: a free-text property, any name, contact or account field, and any
/// date finer than a month. `additionalProperties` is `false`, so a record cannot smuggle one in.
/// `taxonomy_version` is a constant: validate a record against the schema built for its own
/// taxonomy version.
pub fn incident_schema(taxonomy: &CompiledTaxonomy) -> Value {
    let mut properties = Map::new();
    let mut required: Vec<String> = FIXED_FIELDS.iter().map(ToString::to_string).collect();

    properties.insert(
        "taxonomy_version".into(),
        json!({
            "type": "string",
            "const": taxonomy.version,
            "description": "Version of the taxonomy the term ids come from. Validate a record against the schema built for its own version."
        }),
    );
    properties.insert(
        "record_id".into(),
        json!({
            "type": "string",
            "pattern": RECORD_ID_PATTERN,
            "description": "Opaque random identifier (UUID version 4). Never derive it from an intake-tool id, a receipt or a name (red line 9)."
        }),
    );
    properties.insert(
        "occurred_period".into(),
        json!({
            "type": "string",
            "pattern": OCCURRED_PERIOD_PATTERN,
            "description": "When the incident happened: a year (2026) or a year and month (2026-03). Never a day."
        }),
    );

    for axis in &taxonomy.axes {
        let ids: Vec<&str> = axis.active_terms().map(|term| term.id.as_str()).collect();
        properties.insert(
            axis.id.clone(),
            json!({
                "type": "array",
                "uniqueItems": true,
                "items": { "type": "string", "enum": ids },
                "title": axis.label.en,
                "description": format!(
                    "{} An empty list means the record does not say.",
                    axis.description.en
                )
            }),
        );
        required.push(axis.id.clone());
    }

    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "$comment": format!(
            "SPDX-License-Identifier: CC-BY-4.0. Generated by `nancy taxonomy build` from taxonomy {}. Do not edit by hand. A de-identified Nancy-side record: taxonomy values and a coarse period only. It has no free-text property and no name or contact field, and it rejects unknown properties (red lines 1 and 10).",
            taxonomy.version
        ),
        "title": "Nancy incident record (de-identified)",
        "type": "object",
        "additionalProperties": false,
        "required": required,
        "properties": properties
    })
}

// ----------------------------------------------------------------- 2. the docs

/// The fixed words of a docs file.
struct Words {
    title: &'static str,
    intro: [&'static str; 3],
    axis_review: &'static str,
    col_id: &'static str,
    col_label: &'static str,
    col_definition: &'static str,
    col_status: &'static str,
    col_es_review: &'static str,
    draft: &'static str,
    reviewed: &'static str,
    pending: &'static str,
    done: &'static str,
    deprecated: &'static str,
    replaced_by: &'static str,
}

fn words(language: Language) -> Words {
    match language {
        Language::En => Words {
            title: "Nancy incident taxonomy",
            intro: [
                "This file is generated from the taxonomy source files by `nancy taxonomy build`. Do not edit it by hand: change the YAML under `taxonomy/` and build again.",
                "Term ids are stable and never reused. A retired term stays in the taxonomy, marked deprecated with its replacement, and is left out of the incident schema, the Uwazi thesauri and the questionnaire.",
                "Spanish text is marked `pending` until a native Spanish reviewer signs it off. Text that still contains `TODO(es-legal)` needs a lawyer's check first.",
            ],
            axis_review: "Spanish review of this axis's own text",
            col_id: "ID",
            col_label: "Label",
            col_definition: "Definition",
            col_status: "Status",
            col_es_review: "Spanish review",
            draft: "draft",
            reviewed: "reviewed",
            pending: "pending",
            done: "done",
            deprecated: "deprecated",
            replaced_by: "replaced by",
        },
        Language::Es => Words {
            title: "Taxonomía de incidentes de Nancy",
            intro: [
                "Este archivo se genera a partir de los archivos fuente de la taxonomía con `nancy taxonomy build`. No lo edite a mano: cambie los archivos YAML de `taxonomy/` y vuelva a generarlo.",
                "Los identificadores de los términos son estables y no se reutilizan. Un término retirado permanece en la taxonomía, marcado como obsoleto y con su reemplazo, y se excluye del esquema de incidentes, de los tesauros de Uwazi y del cuestionario.",
                "El texto en español figura como `pendiente` hasta que una persona hablante nativa lo revise y lo apruebe. El texto que aún contiene `TODO(es-legal)` debe pasar antes por una revisión jurídica.",
            ],
            axis_review: "Revisión del español del texto propio de este eje",
            col_id: "ID",
            col_label: "Etiqueta",
            col_definition: "Definición",
            col_status: "Estado",
            col_es_review: "Revisión del español",
            draft: "borrador",
            reviewed: "revisado",
            pending: "pendiente",
            done: "hecha",
            deprecated: "obsoleto",
            replaced_by: "reemplazado por",
        },
    }
}

/// A Markdown table cell: one line, with `|` escaped.
fn cell(text: &str) -> String {
    collapse(text).replace('|', "\\|")
}

fn review_word(words: &Words, review: EsReview) -> &'static str {
    match review {
        EsReview::Pending => words.pending,
        EsReview::Done => words.done,
    }
}

/// The taxonomy as a Markdown document in `language`: one table per axis, with the term id, the
/// label and definition in that language, the editorial status and the Spanish review flag.
pub fn render_docs(taxonomy: &CompiledTaxonomy, language: Language) -> String {
    let w = words(language);
    let mut out = String::new();
    // `write!` to a String cannot fail.
    let _ = writeln!(out, "<!-- SPDX-License-Identifier: CC-BY-4.0 -->");
    let _ = writeln!(
        out,
        "<!-- Generated by `nancy taxonomy build` from taxonomy {}. Do not edit by hand. -->\n",
        taxonomy.version
    );
    let _ = writeln!(out, "# {} {}\n", w.title, taxonomy.version);
    for paragraph in w.intro {
        let _ = writeln!(out, "{paragraph}\n");
    }

    let count = |review: EsReview, terms: bool| -> usize {
        if terms {
            taxonomy
                .axes
                .iter()
                .flat_map(|axis| &axis.terms)
                .filter(|term| term.es_review == review)
                .count()
        } else {
            taxonomy
                .axes
                .iter()
                .filter(|axis| axis.es_review == review)
                .count()
        }
    };
    let summary = match language {
        Language::En => format!(
            "Spanish review: terms {} done, {} pending; axes {} done, {} pending.",
            count(EsReview::Done, true),
            count(EsReview::Pending, true),
            count(EsReview::Done, false),
            count(EsReview::Pending, false)
        ),
        Language::Es => format!(
            "Revisión del español: términos {} hechos, {} pendientes; ejes {} hechos, {} pendientes.",
            count(EsReview::Done, true),
            count(EsReview::Pending, true),
            count(EsReview::Done, false),
            count(EsReview::Pending, false)
        ),
    };
    let _ = writeln!(out, "{summary}\n");

    for axis in &taxonomy.axes {
        let _ = writeln!(
            out,
            "## {} (`{}`)\n",
            cell(axis.label.get(language)),
            axis.id
        );
        let _ = writeln!(out, "{}\n", collapse(axis.description.get(language)));
        let _ = writeln!(
            out,
            "{}: {}.\n",
            w.axis_review,
            review_word(&w, axis.es_review)
        );
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} |",
            w.col_id, w.col_label, w.col_definition, w.col_status, w.col_es_review
        );
        let _ = writeln!(out, "|---|---|---|---|---|");
        for term in &axis.terms {
            let mut status = match term.status {
                Status::Draft => w.draft.to_string(),
                Status::Reviewed => w.reviewed.to_string(),
            };
            if term.deprecated {
                status.push_str(", ");
                status.push_str(w.deprecated);
                if let Some(target) = &term.replaced_by {
                    let _ = write!(status, " ({} `{target}`)", w.replaced_by);
                }
            }
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} |",
                term.id,
                cell(term.label.get(language)),
                cell(term.definition.get(language)),
                cell(&status),
                review_word(&w, term.es_review)
            );
        }
        out.push('\n');
    }
    // One blank line between sections, none at the end.
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

// -------------------------------------------------------------- 3. Uwazi CSVs

/// One CSV field, quoted when it holds a delimiter, a quote, a line break or edge whitespace.
fn csv_field(value: &str) -> String {
    if value.contains([',', ';', '"', '\n', '\r']) || value != value.trim() {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

/// The thesaurus CSV for one axis: a header row naming the languages (`English,Spanish`), then
/// one row per active term. No nesting: every axis is a flat list.
pub fn uwazi_csv(axis: &CompiledAxis) -> String {
    let mut out = String::new();
    let header: Vec<&str> = Language::ALL.iter().map(|l| l.uwazi_name()).collect();
    out.push_str(&header.join(","));
    out.push('\n');
    for term in axis.active_terms() {
        let row: Vec<String> = Language::ALL
            .iter()
            .map(|language| csv_field(term.label.get(*language)))
            .collect();
        out.push_str(&row.join(","));
        out.push('\n');
    }
    out
}

/// The path of an axis's thesaurus CSV.
pub fn uwazi_csv_path(axis: &CompiledAxis) -> String {
    format!("uwazi/{}.csv", axis.id)
}

/// The README that ships next to the Uwazi CSVs.
pub fn uwazi_readme(taxonomy: &CompiledTaxonomy) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "<!-- SPDX-License-Identifier: CC-BY-4.0 -->");
    let _ = writeln!(
        out,
        "<!-- Generated by `nancy taxonomy build` from taxonomy {}. Do not edit by hand. -->\n",
        taxonomy.version
    );
    let _ = writeln!(out, "# Uwazi thesauri for taxonomy {}\n", taxonomy.version);
    out.push_str(
        "One CSV per taxonomy axis. Each file is the thesaurus for that axis: a header row `English,Spanish` and one row per active term. Deprecated terms are left out. The text is licensed CC BY 4.0, like the taxonomy.\n\n",
    );
    out.push_str("| File | Axis | Values |\n|---|---|---|\n");
    for axis in &taxonomy.axes {
        let _ = writeln!(
            out,
            "| `{}.csv` | {} | {} |",
            axis.id,
            cell(&axis.label.en),
            axis.active_terms().count()
        );
    }
    out.push_str(
        "\n## How to import\n\n\
1. In the Uwazi instance, turn on English and Spanish. The header names must be the full language names, `English` and `Spanish`.\n\
2. Open Settings > Thesauri. Create a thesaurus for the axis, or select Edit next to an existing one, and give it a name: the Import button stays disabled until the thesaurus has one.\n\
3. Select Import and choose the CSV for that axis. Uwazi saves the thesaurus at once and shows a confirmation.\n\
4. Repeat for each axis, then open each thesaurus and compare it with `docs/taxonomy.en.md` and `docs/taxonomy.es.md` from the same build.\n\n\
## Things to know\n\n\
- Uwazi stores the label from the column of the instance's default language and keeps the other column as the translation for each language that is turned on.\n\
- Importing merges. A value that matches an existing one, ignoring case, is kept and not duplicated, so importing the same file twice changes nothing.\n\
- The CSV carries labels only. Uwazi has no field for the taxonomy term id, so the English label is the link back to the id (see `docs/taxonomy.en.md`). The compiler refuses a taxonomy whose active labels repeat within an axis, ignoring case.\n\
- Each axis is a flat list: no value is nested under another.\n\
- The compiler also refuses labels that Uwazi would misread: one that starts with a hyphen (a nested value) or that reads `null`, `undefined` or `N/A` (dropped as empty).\n\
- The Spanish text is a draft until a native reviewer signs it off (see the Spanish docs file for the status of each term).\n",
    );
    out
}

// ------------------------------------------------- 4. GlobaLeaks questionnaire

const FREE_TEXT_STEP: (&str, &str) = ("In your own words", "Con sus propias palabras");
const FREE_TEXT_LABEL: (&str, &str) = ("What happened?", "¿Qué ocurrió?");
const FREE_TEXT_WARNING: (&str, &str) = (
    "Do not write names, ID or case numbers, addresses, phone numbers, e-mail addresses, account names or any other detail that could identify you or anyone else, especially a child. Describe what happened without them.",
    "No escriba nombres, números de documento o de causa, direcciones, teléfonos, correos electrónicos, nombres de cuenta ni ningún otro dato que pueda identificarle a usted o a otra persona, en especial a un niño o una niña. Cuente lo ocurrido sin esos datos.",
);
const AXIS_HINT: (&str, &str) = (
    "Select all that apply. Leave empty if you do not know.",
    "Seleccione todas las que correspondan. Déjelo vacío si no lo sabe.",
);

fn pair(texts: (&str, &str)) -> Value {
    json!({ "en": texts.0, "es": texts.1 })
}

fn blank_text() -> Value {
    json!({ "en": "", "es": "" })
}

/// A field in the shape GlobaLeaks' admin API expects (`AdminFieldDescRaw`). Ids are empty, so
/// GlobaLeaks assigns its own on import and the file can be imported more than once.
fn gl_field(
    kind: &str,
    label: Value,
    description: Value,
    hint: Value,
    options: Vec<Value>,
) -> Value {
    json!({
        "id": "",
        "instance": "instance",
        "template_id": "",
        "template_override_id": "",
        "step_id": "",
        "fieldgroup_id": "",
        "label": label,
        "description": description,
        "hint": hint,
        "placeholder": blank_text(),
        "multi_entry": false,
        "x": 0,
        "y": 0,
        "width": 0,
        "required": false,
        "type": kind,
        "attrs": {},
        "options": options,
        "children": [],
        "triggered_by_options": []
    })
}

fn gl_option(order: usize, term: &CompiledTerm) -> Value {
    json!({
        "id": "",
        "order": order,
        "label": term.label.json(),
        "hint1": blank_text(),
        "hint2": blank_text(),
        "block_submission": false,
        "score_type": "addition",
        "score_points": 0,
        "trigger_receiver": []
    })
}

fn gl_step(order: usize, label: Value, description: Value, field: Value) -> Value {
    json!({
        "id": "",
        "questionnaire_id": "",
        "order": order,
        "label": label,
        "description": description,
        "children": [field],
        "triggered_by_options": []
    })
}

/// A GlobaLeaks questionnaire (experimental): one step per axis with a multiple-choice field
/// whose options are the active terms, then one step with the free-text field the intake tool
/// already provides, carrying a warning not to write names or contact details.
///
/// No field is required, so "not stated" stays possible, as in the incident schema. The file adds
/// no identity field. Axes are multiple choice (`checkbox` in GlobaLeaks) because a record may
/// carry several values on an axis.
pub fn globaleaks_questionnaire(taxonomy: &CompiledTaxonomy) -> Value {
    let mut steps: Vec<Value> = taxonomy
        .axes
        .iter()
        .enumerate()
        .map(|(order, axis)| {
            let options = axis
                .active_terms()
                .enumerate()
                .map(|(index, term)| gl_option(index, term))
                .collect();
            gl_step(
                order,
                axis.label.json(),
                axis.description.json(),
                gl_field(
                    "checkbox",
                    axis.label.json(),
                    blank_text(),
                    pair(AXIS_HINT),
                    options,
                ),
            )
        })
        .collect();
    steps.push(gl_step(
        taxonomy.axes.len(),
        pair(FREE_TEXT_STEP),
        blank_text(),
        gl_field(
            "textarea",
            pair(FREE_TEXT_LABEL),
            pair(FREE_TEXT_WARNING),
            blank_text(),
            Vec::new(),
        ),
    ));
    json!({
        "id": "",
        "name": format!("Nancy taxonomy {}", taxonomy.version),
        "steps": steps
    })
}

/// The README that ships next to the questionnaire.
pub fn globaleaks_readme(taxonomy: &CompiledTaxonomy) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "<!-- SPDX-License-Identifier: CC-BY-4.0 -->");
    let _ = writeln!(
        out,
        "<!-- Generated by `nancy taxonomy build` from taxonomy {}. Do not edit by hand. -->\n",
        taxonomy.version
    );
    let _ = writeln!(
        out,
        "# GlobaLeaks questionnaire for taxonomy {} (experimental)\n",
        taxonomy.version
    );
    out.push_str(
        "`questionnaire.json` has one step per taxonomy axis, in English and Spanish, and a last step for the reporter's own words. The text is licensed CC BY 4.0, like the taxonomy.\n\n\
## How to import\n\n\
1. Sign in to GlobaLeaks as an administrator and open Questionnaires.\n\
2. Select Import and choose `questionnaire.json`.\n\
3. Choose the imported questionnaire as the questionnaire of the context that should use it.\n\n\
The file carries no ids, so GlobaLeaks creates new ones and the file can be imported again. Delete the earlier copy first if you do not want two.\n\n\
## What is in it\n\n\
- One step per axis, with one multiple-choice (checkbox) field whose options are the active terms. Deprecated terms are left out. No field is required, so a reporter can leave an axis empty.\n\
- A last step with one free-text field and a warning not to write names, numbers, addresses or other details that identify anyone. That field stays in GlobaLeaks. The Nancy-side record has no free text (see `schema/incident.schema.json`).\n\
- No identity field. The file does not add GlobaLeaks' whistleblower-identity field.\n\n\
## Limits\n\n\
- GlobaLeaks does not keep the taxonomy term id: it creates its own option ids. A recipient maps an answer back to a term by its label when promoting a record by hand. Nothing here reads reports automatically.\n\
- Experimental. `docs/research/globaleaks-import-notes.md` in the Nancy repository says what has and has not been tested.\n\
- The Spanish text is a draft until a native reviewer signs it off, and the warning text has not been reviewed by a native speaker either.\n",
    );
    out
}

// ------------------------------------------------------------------- assembling

/// One generated file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Artifact {
    /// Relative to the output directory, with `/` separators.
    pub path: String,
    pub contents: String,
}

/// Every output, sorted by path. Deterministic.
pub fn artifacts(taxonomy: &CompiledTaxonomy) -> Vec<Artifact> {
    let mut files = vec![
        Artifact {
            path: SCHEMA_PATH.into(),
            contents: render_json(incident_schema(taxonomy)),
        },
        Artifact {
            path: DOCS_EN_PATH.into(),
            contents: render_docs(taxonomy, Language::En),
        },
        Artifact {
            path: DOCS_ES_PATH.into(),
            contents: render_docs(taxonomy, Language::Es),
        },
        Artifact {
            path: UWAZI_README_PATH.into(),
            contents: uwazi_readme(taxonomy),
        },
        Artifact {
            path: GLOBALEAKS_PATH.into(),
            contents: render_json(globaleaks_questionnaire(taxonomy)),
        },
        Artifact {
            path: GLOBALEAKS_README_PATH.into(),
            contents: globaleaks_readme(taxonomy),
        },
    ];
    for axis in &taxonomy.axes {
        files.push(Artifact {
            path: uwazi_csv_path(axis),
            contents: uwazi_csv(axis),
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    files
}

fn io_error(path: &Path, source: std::io::Error) -> BuildError {
    BuildError::Io {
        path: path.to_path_buf(),
        source,
    }
}

/// Compile the taxonomy at `taxonomy_dir` and write every output under `out_dir`.
///
/// Returns the relative paths written, sorted. Files are overwritten; files left by an earlier
/// build under a different taxonomy are not removed, so build into an empty directory (or run
/// `make clean`) when you need the whole tree to be reproducible.
pub fn build_all(taxonomy_dir: &Path, out_dir: &Path) -> Result<Vec<String>, BuildError> {
    let taxonomy = compile(taxonomy_dir)?;
    let files = artifacts(&taxonomy);
    for file in &files {
        let target = out_dir.join(&file.path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(|err| io_error(parent, err))?;
        }
        fs::write(&target, file.contents.as_bytes()).map_err(|err| io_error(&target, err))?;
    }
    Ok(files.into_iter().map(|file| file.path).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_fields_are_quoted_only_when_needed() {
        assert_eq!(csv_field("Raw signal"), "Raw signal");
        assert_eq!(
            csv_field("Constitution, art. 19"),
            "\"Constitution, art. 19\""
        );
        assert_eq!(csv_field("say \"hi\""), "\"say \"\"hi\"\"\"");
        assert_eq!(csv_field("a;b"), "\"a;b\"");
        assert_eq!(csv_field(" padded"), "\" padded\"");
    }

    #[test]
    fn json_keys_come_out_sorted_at_every_level() {
        let text = render_json(json!({ "b": { "z": 1, "a": 2 }, "a": [ { "y": 1, "x": 2 } ] }));
        assert_eq!(
            text,
            "{\n  \"a\": [\n    {\n      \"x\": 2,\n      \"y\": 1\n    }\n  ],\n  \"b\": {\n    \"a\": 2,\n    \"z\": 1\n  }\n}\n"
        );
    }

    #[test]
    fn language_codes_are_strict() {
        assert_eq!(Language::from_code("en").unwrap(), Language::En);
        assert_eq!(Language::from_code(" ES ").unwrap(), Language::Es);
        assert!(matches!(
            Language::from_code("fr"),
            Err(BuildError::UnknownLanguage(code)) if code == "fr"
        ));
        assert!(Language::from_code("").is_err());
    }

    #[test]
    fn table_cells_stay_on_one_line_and_escape_pipes() {
        assert_eq!(cell("a | b\n  c"), "a \\| b c");
    }
}
