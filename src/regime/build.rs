// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turning the regime map into a machine-readable file and two pages (Patch 17, step 5).
//!
//! The published build holds reviewed rows only. `include_unreviewed` makes a *draft*: other file
//! names, a banner on every page, and `noindex`, so a draft cannot be mistaken for the real thing.
//! The output has no clock, no random value and no outside address, so the same input always gives
//! the same bytes.

use std::fmt::Write as _;
use std::fs;
use std::path::Path;

use serde_json::{json, Value};

use crate::claims::Bi;
use crate::taxonomy::Issue;

use super::validate::{validate_path, Counts, TaxonomyIds};
use super::{Event, Instrument, Meta, RegimeMap, Review, Row, Source};

#[derive(Debug)]
pub enum BuildError {
    /// The map does not validate; nothing was written.
    Issues(Vec<Issue>),
    Io(String),
}

#[derive(Debug)]
pub struct Built {
    /// File names written, relative to the output directory.
    pub files: Vec<String>,
    /// What went into the files.
    pub included: Counts,
    /// What was left out because no lawyer has reviewed it.
    pub withheld: usize,
    pub draft: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    En,
    Es,
}

impl Lang {
    fn code(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Es => "es",
        }
    }
    fn t<'a>(self, en: &'a str, es: &'a str) -> &'a str {
        match self {
            Lang::En => en,
            Lang::Es => es,
        }
    }
    fn bi(self, text: &Bi) -> &str {
        self.t(&text.en, &text.es)
    }
}

/// What is shown: the rows that are kept, and whether this is a draft.
struct View<'a> {
    taxonomy: &'a TaxonomyIds,
    instruments: Vec<&'a Instrument>,
    events: Vec<&'a Event>,
    rows: Vec<&'a Row>,
    withheld: usize,
    draft: bool,
    es_pending: bool,
}

const NOT_LEGAL_ADVICE_EN: &str = "This is not legal advice. It is a dated map built from the sources listed on each row. A gap is an analysis for lawyers to review, never a legal conclusion.";
const NOT_LEGAL_ADVICE_ES: &str = "Esto no es asesoría jurídica. Es un mapa fechado, construido con las fuentes que se indican en cada fila. Una brecha es un análisis que los abogados deben revisar, nunca una conclusión jurídica.";

fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c if c < ' ' && c != '\n' => {}
            c => out.push(c),
        }
    }
    out
}

fn source_json(s: &Source) -> Value {
    json!({"url": s.url, "kind": s.kind.as_str(), "note": s.note, "retrieved": s.retrieved})
}

fn review_json(r: &Review) -> Value {
    json!({"state": r.state.as_str(), "by": r.by, "date": r.date})
}

fn label_json(taxonomy: &TaxonomyIds, axis: &str, id: &str) -> Value {
    match taxonomy.term(axis, id) {
        Some(t) => json!({"id": id, "label": {"en": t.en, "es": t.es}}),
        None => json!({"id": id}),
    }
}

fn bi_json(b: &Bi) -> Value {
    json!({"en": b.en, "es": b.es})
}

fn machine_file(view: &View) -> Value {
    let t = view.taxonomy;
    let draft = view.draft;
    let instruments: Vec<Value> = view
        .instruments
        .iter()
        .map(|i| {
            let mut v = json!({
                "id": i.id,
                "regime_term": i.regime_term,
                "kind": i.kind.as_str(),
                "citation": i.citation,
                "title": bi_json(&i.title),
                "status": i.status.as_str(),
                "status_note": i.status_note.as_ref().map(bi_json),
                "externado": i.externado.iter().map(|id| match t.externado_record(id) {
                    Some(r) => json!({"id": id, "name": r.name, "url": r.url}),
                    None => json!({"id": id}),
                }).collect::<Vec<_>>(),
                "scheduled_change": i.scheduled_change.as_ref()
                    .map(|c| json!({"date": c.date, "what": bi_json(&c.what)})),
                "status_verified_on": i.status_verified_on,
                "status_verified_url": i.status_verified_url,
                "as_of": i.as_of,
                "review": review_json(&i.review),
                "sources": i.sources.iter().map(source_json).collect::<Vec<_>>(),
            });
            if draft {
                v["open_items"] = json!(i.open_items);
            }
            v
        })
        .collect();
    let events: Vec<Value> = view
        .events
        .iter()
        .map(|e| {
            let mut v = json!({
                "id": e.id,
                "date": e.date,
                "kind": e.kind.as_str(),
                "instruments": e.instruments,
                "text": bi_json(&e.text),
                "as_of": e.as_of,
                "review": review_json(&e.review),
                "sources": e.sources.iter().map(source_json).collect::<Vec<_>>(),
            });
            if draft {
                v["open_items"] = json!(e.open_items);
            }
            v
        })
        .collect();
    let coverage: Vec<Value> = view
        .rows
        .iter()
        .map(|r| {
            let mut v = json!({
                "id": r.id,
                "title": bi_json(&r.title),
                "harm_types": r.harm_types.iter().map(|id| label_json(t, "harm_type", id)).collect::<Vec<_>>(),
                "data_layers": r.data_layers.iter().map(|id| label_json(t, "data_layer", id)).collect::<Vec<_>>(),
                "contexts": r.contexts.iter().map(|id| label_json(t, "context", id)).collect::<Vec<_>>(),
                "plausibly_covered_by": r.plausibly_covered_by.iter()
                    .map(|l| json!({"instrument": l.instrument, "why": bi_json(&l.why)}))
                    .collect::<Vec<_>>(),
                "gaps": r.gaps.iter()
                    .map(|g| json!({"id": g.id, "kind": g.kind.as_str(), "text": bi_json(&g.text)}))
                    .collect::<Vec<_>>(),
                "as_of": r.as_of,
                "review": review_json(&r.review),
                "sources": r.sources.iter().map(source_json).collect::<Vec<_>>(),
            });
            if draft {
                v["open_items"] = json!(r.open_items);
            }
            v
        })
        .collect();
    json!({
        "format": "nancy-regime-map",
        "format_version": 1,
        "publishable": !draft,
        "taxonomy_version": t.version,
        "not_legal_advice": {"en": NOT_LEGAL_ADVICE_EN, "es": NOT_LEGAL_ADVICE_ES},
        "spanish_text_reviewed": !view.es_pending,
        "withheld_unreviewed_rows": view.withheld,
        "instruments": instruments,
        "timeline": events,
        "coverage": coverage,
    })
}

const CSS: &str = "\
:root{--bg:#fff;--fg:#1b1b1b;--mute:#555;--line:#d4d4d4;--card:#f6f6f4;--warn:#fff1f0;--warnline:#c0392b}\
@media(prefers-color-scheme:dark){:root{--bg:#161616;--fg:#e8e8e8;--mute:#aaa;--line:#3a3a3a;--card:#1f1f1f;--warn:#3a1d1a;--warnline:#e5655a}}\
body{margin:0;background:var(--bg);color:var(--fg);font:16px/1.55 system-ui,sans-serif}\
main{max-width:56rem;margin:0 auto;padding:1.5rem 1rem 4rem}\
h1{font-size:1.6rem}h2{margin-top:2.5rem;border-bottom:1px solid var(--line);padding-bottom:.3rem}\
article{background:var(--card);border:1px solid var(--line);border-radius:6px;padding:.8rem 1rem;margin:1rem 0}\
article h3{margin:.1rem 0 .4rem;font-size:1.05rem}\
.mute{color:var(--mute);font-size:.9rem}.tag{display:inline-block;border:1px solid var(--line);border-radius:4px;padding:0 .4rem;font-size:.8rem;margin-right:.3rem}\
.banner{background:var(--warn);border:2px solid var(--warnline);padding:.8rem 1rem;border-radius:6px;margin:1rem 0}\
table{border-collapse:collapse;width:100%}td,th{border-bottom:1px solid var(--line);padding:.4rem .5rem;text-align:left;vertical-align:top}\
.wide{overflow-x:auto}a{color:inherit}";

fn sources_html(lang: Lang, sources: &[Source]) -> String {
    let mut out = String::new();
    out.push_str("<ul class=\"mute\">");
    for s in sources {
        let kind = match s.kind {
            super::SourceKind::Primary => lang.t("primary", "primaria"),
            super::SourceKind::OfficialSummary => lang.t("official summary", "resumen oficial"),
            super::SourceKind::Secondary => lang.t("secondary", "secundaria"),
        };
        let seen = match &s.retrieved {
            Some(d) => format!("{} {}", lang.t("seen", "visto"), esc(d)),
            None => lang
                .t("not seen by the drafter", "no visto por quien redactó")
                .to_string(),
        };
        let note = s
            .note
            .as_deref()
            .map(|n| format!(": {}", esc(n)))
            .unwrap_or_default();
        let _ = write!(
            out,
            "<li><span class=\"tag\">{kind}</span><a href=\"{url}\" rel=\"noopener\">{url}</a>{note} ({seen})</li>",
            url = esc(&s.url)
        );
    }
    out.push_str("</ul>");
    out
}

fn review_html(lang: Lang, as_of: &str, review: &Review) -> String {
    let state = if review.is_reviewed() {
        format!(
            "{} {}",
            lang.t("Reviewed by a lawyer on", "Revisado por un abogado el"),
            esc(review.date.as_deref().unwrap_or("?"))
        )
    } else {
        lang.t("Not reviewed by a lawyer", "Sin revisión de un abogado")
            .to_string()
    };
    format!(
        "<p class=\"mute\">{} {}. {}.</p>",
        lang.t("As of", "Al"),
        esc(as_of),
        state
    )
}

fn open_items_html(items: &[String]) -> String {
    if items.is_empty() {
        return String::new();
    }
    let mut out = String::from(
        "<p class=\"mute\"><strong>Open items (maintainers):</strong></p><ul class=\"mute\">",
    );
    for item in items {
        let _ = write!(out, "<li>{}</li>", esc(item));
    }
    out.push_str("</ul>");
    out
}

fn page(view: &View, lang: Lang) -> String {
    let t = view.taxonomy;
    let title = lang.t("Chile regime map", "Mapa de regímenes de Chile");
    let mut h = String::new();
    let _ = write!(
        h,
        "<!doctype html><html lang=\"{}\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">{}<title>{}{}</title><style>{}</style></head><body><main>",
        lang.code(),
        if view.draft { "<meta name=\"robots\" content=\"noindex\">" } else { "" },
        if view.draft { "DRAFT: " } else { "" },
        esc(title),
        CSS
    );
    let _ = write!(h, "<h1>{}</h1>", esc(title));
    if view.draft {
        h.push_str("<div class=\"banner\"><strong>DRAFT: NOT REVIEWED BY LAWYERS. NOT FOR PUBLICATION. / BORRADOR: SIN REVISIÓN DE ABOGADOS. NO PUBLICAR.</strong><br>Rows no lawyer has reviewed are included. Keep this file local.</div>");
    } else if view.instruments.is_empty() && view.events.is_empty() && view.rows.is_empty() {
        let _ = write!(
            h,
            "<div class=\"banner\">{}</div>",
            lang.t(
                "Nothing is published yet: no row has been reviewed by Kamanau's lawyers.",
                "Aún no se publica nada: ninguna fila ha sido revisada por los abogados de Kamanau."
            )
        );
    }
    let _ = write!(
        h,
        "<p>{}</p>",
        esc(lang.t(NOT_LEGAL_ADVICE_EN, NOT_LEGAL_ADVICE_ES))
    );
    if view.es_pending {
        let _ = write!(
            h,
            "<p class=\"mute\">{}</p>",
            lang.t(
                "The Spanish text has not yet been read by a native legal reader.",
                "El texto en español aún no ha sido leído por una persona hispanohablante nativa con formación jurídica."
            )
        );
    }
    let _ = write!(
        h,
        "<h2>{}</h2><ul><li>{}</li><li>{}</li><li>{}</li></ul>",
        lang.t("How to read this page", "Cómo leer esta página"),
        lang.t(
            "Every row has an \"as of\" date. The law and the sources can change after it.",
            "Cada fila tiene una fecha \"al\". La ley y las fuentes pueden cambiar después."
        ),
        lang.t(
            "\"Subject match\" means an instrument is about the same subject. It does not say that the instrument applies, was in force at the time, or was breached.",
            "\"Coincidencia de materia\" significa que un instrumento trata el mismo tema. No dice que se aplique, que estuviera vigente en su momento ni que se haya infringido."
        ),
        lang.t(
            "A gap is a question or an analysis for lawyers to review. It is not a legal conclusion.",
            "Una brecha es una pregunta o un análisis que los abogados deben revisar. No es una conclusión jurídica."
        ),
    );

    // Timeline
    let _ = write!(h, "<h2>{}</h2>", lang.t("Timeline", "Cronología"));
    if view.events.is_empty() {
        let _ = write!(
            h,
            "<p class=\"mute\">{}</p>",
            lang.t("No reviewed events.", "Sin eventos revisados.")
        );
    } else {
        h.push_str("<div class=\"wide\"><table><thead><tr>");
        let _ = write!(
            h,
            "<th>{}</th><th>{}</th><th>{}</th></tr></thead><tbody>",
            lang.t("Date", "Fecha"),
            lang.t("Event", "Evento"),
            lang.t("Sources", "Fuentes")
        );
        let mut events = view.events.clone();
        events.sort_by(|a, b| (&a.date, &a.id).cmp(&(&b.date, &b.id)));
        for e in events {
            let _ = write!(
                h,
                "<tr id=\"event-{id}\"><td>{date}<br><span class=\"tag\">{kind}</span></td><td>{text}{review}{open}</td><td>{sources}</td></tr>",
                id = esc(&e.id),
                date = esc(&e.date),
                kind = e.kind.as_str(),
                text = esc(lang.bi(&e.text)),
                review = review_html(lang, &e.as_of, &e.review),
                open = if view.draft { open_items_html(&e.open_items) } else { String::new() },
                sources = sources_html(lang, &e.sources),
            );
        }
        h.push_str("</tbody></table></div>");
    }

    // Instruments
    let _ = write!(h, "<h2>{}</h2>", lang.t("Instruments", "Instrumentos"));
    if view.instruments.is_empty() {
        let _ = write!(
            h,
            "<p class=\"mute\">{}</p>",
            lang.t("No reviewed instruments.", "Sin instrumentos revisados.")
        );
    }
    for i in &view.instruments {
        let _ = write!(
            h,
            "<article id=\"instrument-{}\"><h3>{}</h3><p class=\"mute\">{} <span class=\"tag\">{}</span><span class=\"tag\">{}</span></p>",
            esc(&i.id),
            esc(lang.bi(&i.title)),
            esc(&i.citation),
            i.kind.as_str(),
            i.status.as_str()
        );
        if let Some(note) = &i.status_note {
            let _ = write!(h, "<p>{}</p>", esc(lang.bi(note)));
        }
        if let Some(c) = &i.scheduled_change {
            let _ = write!(
                h,
                "<p><strong>{} {}:</strong> {}</p>",
                lang.t("Scheduled change on", "Cambio programado el"),
                esc(&c.date),
                esc(lang.bi(&c.what))
            );
        }
        if let (Some(on), Some(url)) = (&i.status_verified_on, &i.status_verified_url) {
            let _ = write!(
                h,
                "<p class=\"mute\">{} {}: <a href=\"{url}\" rel=\"noopener\">{url}</a></p>",
                lang.t(
                    "Status read on the Chamber's site on",
                    "Estado leído en el sitio de la Cámara el"
                ),
                esc(on),
                url = esc(url)
            );
        }
        for id in &i.externado {
            if let Some(r) = t.externado_record(id) {
                let _ = write!(
                    h,
                    "<p class=\"mute\">{} <a href=\"{}\" rel=\"noopener\">{} ({})</a></p>",
                    lang.t(
                        "Externado database record:",
                        "Registro en la base de datos de Externado:"
                    ),
                    esc(&r.url),
                    esc(&r.name),
                    esc(id)
                );
            }
        }
        h.push_str(&sources_html(lang, &i.sources));
        h.push_str(&review_html(lang, &i.as_of, &i.review));
        if view.draft {
            h.push_str(&open_items_html(&i.open_items));
        }
        h.push_str("</article>");
    }

    // Coverage
    let _ = write!(
        h,
        "<h2>{}</h2><p class=\"mute\">{}</p>",
        lang.t(
            "Which rules may cover which incidents, and where the answer is unclear",
            "Qué normas pueden cubrir qué incidentes, y dónde la respuesta no es clara"
        ),
        lang.t(
            "One entry per kind of incident in the taxonomy, and cross-cutting entries.",
            "Una entrada por cada tipo de incidente de la taxonomía, y entradas transversales."
        )
    );
    if view.rows.is_empty() {
        let _ = write!(
            h,
            "<p class=\"mute\">{}</p>",
            lang.t("No reviewed entries.", "Sin entradas revisadas.")
        );
    }
    for r in &view.rows {
        let label = |axis: &str, ids: &[String]| -> String {
            ids.iter()
                .map(|id| {
                    let text = t
                        .term(axis, id)
                        .map(|term| lang.t(&term.en, &term.es).to_string())
                        .unwrap_or_else(|| id.clone());
                    format!("<span class=\"tag\">{}</span>", esc(&text))
                })
                .collect::<Vec<_>>()
                .join("")
        };
        let _ = write!(
            h,
            "<article id=\"row-{}\"><h3>{}</h3>",
            esc(&r.id),
            esc(lang.bi(&r.title))
        );
        let mut scope = String::new();
        for (en, es, axis, ids) in [
            (
                "Incident types",
                "Tipos de incidente",
                "harm_type",
                &r.harm_types,
            ),
            (
                "Data layers",
                "Capas de datos",
                "data_layer",
                &r.data_layers,
            ),
            ("Contexts", "Contextos", "context", &r.contexts),
        ] {
            if !ids.is_empty() {
                let _ = write!(scope, "{}: {} ", lang.t(en, es), label(axis, ids));
            }
        }
        if scope.is_empty() {
            let _ = write!(scope, "{}", lang.t("Cross-cutting", "Transversal"));
        }
        let _ = write!(h, "<p class=\"mute\">{scope}</p>");
        let _ = write!(
            h,
            "<p><strong>{}</strong></p><ul>",
            lang.t(
                "Instruments that may bear on it (subject match only)",
                "Instrumentos que pueden incidir (solo coincidencia de materia)"
            )
        );
        for l in &r.plausibly_covered_by {
            let name = view
                .instruments
                .iter()
                .find(|i| i.id == l.instrument)
                .map(|i| lang.bi(&i.title).to_string())
                .unwrap_or_else(|| l.instrument.clone());
            let _ = write!(
                h,
                "<li><a href=\"#instrument-{}\">{}</a>: {}</li>",
                esc(&l.instrument),
                esc(&name),
                esc(lang.bi(&l.why))
            );
        }
        h.push_str("</ul>");
        if !r.gaps.is_empty() {
            let _ = write!(
                h,
                "<p><strong>{}</strong></p><ul>",
                lang.t("Where the answer is unclear (analysis for lawyers to review, not a legal conclusion)", "Dónde la respuesta no es clara (análisis para revisión de abogados, no una conclusión jurídica)")
            );
            for g in &r.gaps {
                let kind = match g.kind {
                    super::GapKind::Question => lang.t("Question", "Pregunta"),
                    super::GapKind::Analysis => lang.t("Analysis", "Análisis"),
                };
                let _ = write!(
                    h,
                    "<li><span class=\"tag\">{kind}</span>{}</li>",
                    esc(lang.bi(&g.text))
                );
            }
            h.push_str("</ul>");
        }
        h.push_str(&sources_html(lang, &r.sources));
        h.push_str(&review_html(lang, &r.as_of, &r.review));
        if view.draft {
            h.push_str(&open_items_html(&r.open_items));
        }
        h.push_str("</article>");
    }
    h.push_str("</main></body></html>\n");
    h
}

fn write_file(out: &Path, name: &str, content: &str) -> Result<(), BuildError> {
    fs::write(out.join(name), content)
        .map_err(|err| BuildError::Io(format!("cannot write {}: {err}", out.join(name).display())))
}

/// Validate, then write the machine-readable file and the two pages into `out`.
pub fn build(
    dir: &Path,
    taxonomy_dir: &Path,
    out: &Path,
    include_unreviewed: bool,
) -> Result<Built, BuildError> {
    let report = validate_path(dir, taxonomy_dir);
    if !report.is_ok() {
        return Err(BuildError::Issues(report.issues));
    }
    let map: &RegimeMap = report.map.as_ref().expect("a valid report has a map");
    let keep = |r: &Review| include_unreviewed || r.is_reviewed();
    let view = View {
        taxonomy: &report.taxonomy,
        instruments: map
            .instruments
            .iter()
            .filter(|i| keep(i.review()))
            .collect(),
        events: map.events.iter().filter(|e| keep(e.review())).collect(),
        rows: map.rows.iter().filter(|r| keep(r.review())).collect(),
        withheld: 0,
        draft: include_unreviewed,
        es_pending: !map.es_pending.is_empty(),
    };
    let total = map.instruments.len() + map.events.len() + map.rows.len();
    let included = view.instruments.len() + view.events.len() + view.rows.len();
    let view = View {
        withheld: total - included,
        ..view
    };

    fs::create_dir_all(out)
        .map_err(|err| BuildError::Io(format!("cannot create {}: {err}", out.display())))?;
    let names: [(&str, String); 3] = if include_unreviewed {
        [
            ("regime.draft.json", String::new()),
            ("draft.en.html", page(&view, Lang::En)),
            ("draft.es.html", page(&view, Lang::Es)),
        ]
    } else {
        [
            ("regime.json", String::new()),
            ("index.en.html", page(&view, Lang::En)),
            ("index.es.html", page(&view, Lang::Es)),
        ]
    };
    let mut json_text = serde_json::to_string_pretty(&machine_file(&view))
        .map_err(|err| BuildError::Io(format!("cannot write the machine-readable file: {err}")))?;
    json_text.push('\n');
    let mut files = Vec::new();
    for (name, content) in names {
        let content = if name.ends_with(".json") {
            json_text.clone()
        } else {
            content
        };
        write_file(out, name, &content)?;
        files.push(name.to_string());
    }

    let mut included_counts = Counts {
        instruments: view.instruments.len(),
        events: view.events.len(),
        rows: view.rows.len(),
        ..Counts::default()
    };
    included_counts.instruments_reviewed = view
        .instruments
        .iter()
        .filter(|i| i.review.is_reviewed())
        .count();
    included_counts.events_reviewed = view
        .events
        .iter()
        .filter(|e| e.review.is_reviewed())
        .count();
    included_counts.rows_reviewed = view.rows.iter().filter(|r| r.review.is_reviewed()).count();
    Ok(Built {
        files,
        included: included_counts,
        withheld: view.withheld,
        draft: include_unreviewed,
    })
}
