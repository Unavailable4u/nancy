// SPDX-License-Identifier: AGPL-3.0-or-later
//! The report template (Patch 18, step 3): findings, method, limits, gaps by regime,
//! recommendations, and an appendix of public cases, in English and Spanish Markdown.
//!
//! The report is made from a [`Release`], never from the counts before suppression, so it cannot
//! show more than the release does. It has no clock, no percentage and no cross-tabulation. The
//! recommendations are a template for people to fill in; Nancy does not write advice.
//!
//! A report made from a release that is not `publishable` carries a DRAFT banner (red line 5).

use std::fmt::Write as _;

use crate::taxonomy::build::CompiledTaxonomy;

use super::Release;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Es,
}

impl Lang {
    pub fn code(self) -> &'static str {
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
}

/// A gap a lawyer has reviewed, as the regime map holds it.
#[derive(Debug, Clone)]
pub struct GapRow {
    pub row_id: String,
    pub title: (String, String),
    pub harm_types: Vec<String>,
    /// `(kind, text in English, text in Spanish)`.
    pub gaps: Vec<(String, String, String)>,
}

/// What the report says about the regime map: how many rows exist, and the reviewed ones.
#[derive(Debug, Clone, Default)]
pub struct RegimeInput {
    pub rows_total: usize,
    pub reviewed: Vec<GapRow>,
}

/// A public case for the appendix. Public cases need no suppression.
#[derive(Debug, Clone)]
pub struct CaseRef {
    pub slug: String,
    pub title: String,
    pub jurisdiction: String,
    pub court_or_body: String,
}

pub struct ReportInput<'a> {
    pub release: &'a Release,
    pub taxonomy: &'a CompiledTaxonomy,
    pub regime: &'a RegimeInput,
    pub cases: &'a [CaseRef],
}

/// Plain text for a Markdown table cell or line: no pipe, no line break.
fn plain(text: &str) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .replace('|', "/")
}

/// More than half the cells hidden: the counts say little, and the report says so.
fn heavy(release: &Release) -> bool {
    let (shown, hidden) = release.cell_counts();
    release.records.is_none() || hidden > shown
}

pub fn render(input: &ReportInput<'_>, lang: Lang) -> String {
    let release = input.release;
    let k = release.k;
    let mut out = String::new();
    let _ = writeln!(out, "<!-- SPDX-License-Identifier: CC-BY-4.0 -->");
    let _ = writeln!(
        out,
        "# {}\n",
        lang.t(
            "Aggregate report: incidents of mental and biometric privacy",
            "Informe agregado: incidentes de privacidad mental y biométrica"
        )
    );
    if !release.publishable {
        let _ = writeln!(
            out,
            "> **{}** {}\n",
            lang.t("DRAFT. NOT FOR PUBLICATION.", "BORRADOR. NO PUBLICAR."),
            lang.t(
                &format!(
                    "The threshold k = {k} is a placeholder. Nobody responsible has set it or recorded the decision (red line 5), so no number below may be quoted outside the project."
                ),
                &format!(
                    "El umbral k = {k} es provisional. Nadie responsable lo ha fijado ni ha registrado la decisión (línea roja 5), así que ningún número de abajo puede citarse fuera del proyecto."
                ),
            )
        );
    }
    if lang == Lang::Es {
        let _ = writeln!(
            out,
            "> El texto en español lo redactó un asistente de IA y ningún lector nativo lo ha revisado.\n"
        );
    }

    // 1. Findings
    let _ = writeln!(out, "## {}\n", lang.t("1. Findings", "1. Hallazgos"));
    match release.records {
        Some(n) => {
            let _ = writeln!(
                out,
                "{}\n",
                lang.t(
                    &format!("The release counts **{n}** records."),
                    &format!("La publicación cuenta **{n}** registros."),
                )
            );
        }
        None => {
            let _ = writeln!(
                out,
                "{}\n",
                lang.t(
                    &format!("There are fewer than {k} records. No count is published, not even the total."),
                    &format!("Hay menos de {k} registros. No se publica ningún recuento, ni siquiera el total."),
                )
            );
        }
    }
    if heavy(release) {
        let _ = writeln!(
            out,
            "> **{}** {}\n",
            lang.t("Most counts are withheld.", "La mayoría de los recuentos están reservados."),
            lang.t(
                "The numbers are not representative of all incidents: they cover only the cases that reached the promotion gate, and a small dataset hides most cells. Read the qualitative findings and the consented case studies, not these counts, for the substance.",
                "Los números no son representativos de todos los incidentes: cubren solo los casos que llegaron a la promoción, y un conjunto pequeño oculta la mayoría de las celdas. Para el fondo, lea los hallazgos cualitativos y los estudios de caso consentidos, no estos recuentos."
            )
        );
    }
    for axis in &release.axes {
        let Some(compiled) = input.taxonomy.axes.iter().find(|a| a.id == axis.axis) else {
            continue;
        };
        let label = lang.t(&compiled.label.en, &compiled.label.es);
        let _ = writeln!(out, "### {}\n", plain(label));
        let _ = writeln!(
            out,
            "| {} | {} |\n|---|---:|",
            lang.t("Term", "Término"),
            lang.t("Records", "Registros")
        );
        for cell in &axis.cells {
            let term = compiled.terms.iter().find(|t| t.id == cell.term);
            let name = term.map_or(cell.term.as_str(), |t| lang.t(&t.label.en, &t.label.es));
            let value = cell.count.map_or_else(
                || lang.t("withheld", "reservado").to_string(),
                |n| n.to_string(),
            );
            let _ = writeln!(out, "| {} | {} |", plain(name), value);
        }
        out.push('\n');
    }

    // 2. Method
    let _ = writeln!(out, "## {}\n", lang.t("2. Method", "2. Método"));
    let _ = writeln!(
        out,
        "{}\n",
        lang.t(
            &format!(
                "Records are the de-identified records that passed the promotion gate (taxonomy version {}). Each record is counted once under every term it carries on an axis, so the counts of one axis can add up to more than the number of records. A count below k = {k} is withheld, and so are further cells chosen so that the withheld ones cannot be worked out by subtraction. A cell that holds almost every record is withheld too. Nothing is shown as a percentage, and no two axes are combined.",
                release.taxonomy_version
            ),
            &format!(
                "Los registros son los registros desidentificados que pasaron la promoción (versión de taxonomía {}). Cada registro se cuenta una vez bajo cada término que tiene en un eje, así que los recuentos de un eje pueden sumar más que el número de registros. Un recuento menor que k = {k} se reserva, y también otras celdas elegidas para que las reservadas no puedan deducirse por resta. También se reserva una celda que contiene casi todos los registros. Nada se muestra como porcentaje y no se combinan dos ejes.",
                release.taxonomy_version
            ),
        )
    );

    // 3. Limits
    let _ = writeln!(out, "## {}\n", lang.t("3. Limits", "3. Límites"));
    let limits_en = [
        "The records are the cases that reached the gate. They are not a sample of all incidents, and the counts do not estimate how common anything is.",
        "k is a protection against identifying a person, not a statistical guarantee. An outside reviewer's attempt to re-identify records has not been made for this release.",
        "Two releases can reveal what each hides. The differencing check compares only the releases it is given.",
        "A record is a taxonomy classification chosen by a person at promotion. Classification can differ between people.",
        "Withheld cells are withheld on purpose. A withheld count says nothing about whether the true count is small.",
    ];
    let limits_es = [
        "Los registros son los casos que llegaron a la promoción. No son una muestra de todos los incidentes, y los recuentos no estiman cuán frecuente es nada.",
        "k protege contra la identificación de una persona; no es una garantía estadística. No se ha hecho un intento externo de reidentificar registros para esta publicación.",
        "Dos publicaciones pueden revelar lo que cada una oculta. La verificación de diferencias solo compara las publicaciones que recibe.",
        "Un registro es una clasificación de la taxonomía elegida por una persona al promover. La clasificación puede variar entre personas.",
        "Las celdas reservadas lo están a propósito. Un recuento reservado no dice si el recuento real es pequeño.",
    ];
    let limits = if lang == Lang::En {
        &limits_en
    } else {
        &limits_es
    };
    for item in limits {
        let _ = writeln!(out, "- {item}");
    }
    out.push('\n');

    // 4. Gaps by regime
    let _ = writeln!(
        out,
        "## {}\n",
        lang.t("4. Gaps by regime", "4. Vacíos por régimen")
    );
    if input.regime.reviewed.is_empty() {
        let _ = writeln!(
            out,
            "{}\n",
            lang.t(
                &format!(
                    "No row of the Chile regime map has been reviewed by a lawyer ({} rows in the map), so no gap is listed here (red line 8).",
                    input.regime.rows_total
                ),
                &format!(
                    "Ninguna fila del mapa de régimen de Chile ha sido revisada por un abogado ({} filas en el mapa), así que aquí no se enumera ningún vacío (línea roja 8).",
                    input.regime.rows_total
                ),
            )
        );
    } else {
        let _ = writeln!(
            out,
            "{}\n",
            lang.t(
                "Rows reviewed by a lawyer. A gap is a question or an analysis, not a legal conclusion.",
                "Filas revisadas por un abogado. Un vacío es una pregunta o un análisis, no una conclusión legal."
            )
        );
        for row in &input.regime.reviewed {
            let title = lang.t(&row.title.0, &row.title.1);
            let _ = writeln!(out, "### {} (`{}`)\n", plain(title), row.row_id);
            if !row.harm_types.is_empty() {
                let _ = writeln!(
                    out,
                    "{}: {}\n",
                    lang.t("Kinds of harm", "Tipos de daño"),
                    row.harm_types.join(", ")
                );
            }
            for (kind, en, es) in &row.gaps {
                let _ = writeln!(out, "- ({kind}) {}", plain(lang.t(en, es)));
            }
            out.push('\n');
        }
    }

    // 5. Recommendations
    let _ = writeln!(
        out,
        "## {}\n",
        lang.t("5. Recommendations", "5. Recomendaciones")
    );
    let _ = writeln!(
        out,
        "{}\n",
        lang.t(
            "*Template. Nancy does not write recommendations. People at Kamanau fill this in, after reading sections 1 to 4, and a lawyer reads anything about the law.*",
            "*Plantilla. Nancy no redacta recomendaciones. Las personas de Kamanau lo completan después de leer las secciones 1 a 4, y un abogado lee todo lo que trate de la ley.*"
        )
    );
    let prompts_en = [
        "For legislators: what the record shows that the rules do not address, and the evidence for it.",
        "For regulators: what a complaint about this kind of incident needs to contain, and what would make it easier to bring.",
        "For companies: what the public terms say, and what remedy was sought.",
    ];
    let prompts_es = [
        "Para legisladores: lo que el registro muestra que las normas no abordan, y la evidencia.",
        "Para reguladores: qué debe contener una reclamación sobre este tipo de incidente y qué la haría más fácil de presentar.",
        "Para empresas: lo que dicen los términos públicos y qué reparación se pidió.",
    ];
    let prompts = if lang == Lang::En {
        &prompts_en
    } else {
        &prompts_es
    };
    for item in prompts {
        let _ = writeln!(out, "- {item} _(to be written / por redactar)_");
    }
    out.push('\n');

    // Appendix
    let _ = writeln!(
        out,
        "## {}\n",
        lang.t("Appendix: public cases", "Apéndice: casos públicos")
    );
    let _ = writeln!(
        out,
        "{}\n",
        lang.t(
            "Public court and regulator records, listed as they are published. They are not counted above, and they need no suppression.",
            "Registros públicos de tribunales y reguladores, enumerados tal como se publican. No se cuentan arriba y no necesitan supresión."
        )
    );
    if input.cases.is_empty() {
        let _ = writeln!(
            out,
            "{}",
            lang.t(
                "No public case was given.",
                "No se dio ningún caso público."
            )
        );
    }
    for case in input.cases {
        let _ = writeln!(
            out,
            "- {} ({}, {}) `{}`",
            plain(&case.title),
            plain(&case.jurisdiction),
            plain(&case.court_or_body),
            case.slug
        );
    }
    out
}
