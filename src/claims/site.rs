// SPDX-License-Identifier: AGPL-3.0-or-later
//! The feed and the static site (Patch 16, step 3): two Atom feeds and a few pages, English and
//! Spanish, made from the entries folder alone. The same entries give the same bytes.
//!
//! Every value is escaped, and every link was checked to be `https`. The quoted passages are other
//! people's text.

use std::collections::BTreeMap;

use super::entry::{Correction, CorrectionKind, Published};
use super::{Bi, ChangeClass};

const POLICY_EN: &str = include_str!("../../docs/claims/correction-policy.en.md");
const POLICY_ES: &str = include_str!("../../docs/claims/correction-policy.es.md");

/// Where the site will be served and where errors are reported.
pub struct SiteConfig {
    /// `https` address of the site, without a trailing slash.
    pub site_url: String,
    /// `https` or `mailto` address for reporting errors.
    pub contact: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lang {
    En,
    Es,
}

struct Words {
    code: &'static str,
    title: &'static str,
    intro: &'static str,
    index: &'static str,
    feed: &'static str,
    policy: &'static str,
    other_index: &'static str,
    other_name: &'static str,
    report: &'static str,
    recorded: &'static str,
    approved: &'static str,
    earlier: &'static str,
    later: &'static str,
    version_of: &'static str,
    between: &'static str,
    related: &'static str,
    connection: &'static str,
    correction: &'static str,
    retraction: &'static str,
    retracted: &'static str,
    empty: &'static str,
}

const EN: Words = Words {
    code: "en",
    title: "Changes to tagged clauses",
    intro: "Each entry was reviewed by a person. It says what text differs between two recorded versions, not why, and not whether it is lawful or true. Passages are quoted in the language of the document.",
    index: "index.html",
    feed: "feed.en.xml",
    policy: "corrections.html",
    other_index: "index.es.html",
    other_name: "Español",
    report: "Report an error",
    recorded: "Newer version recorded by the collection on",
    approved: "Reviewed and published on",
    earlier: "Earlier passage",
    later: "Later passage",
    version_of: "version recorded on",
    between: "Recorded versions between these two that are not compared here",
    related: "Related public case",
    connection: "source for the connection",
    correction: "Correction",
    retraction: "Retraction",
    retracted: "This entry was retracted.",
    empty: "No entries yet.",
};

const ES: Words = Words {
    code: "es",
    title: "Cambios en cláusulas etiquetadas",
    intro: "Una persona revisó cada entrada. Dice qué texto difiere entre dos versiones registradas, no por qué, ni si es lícito o verdadero. Los pasajes se citan en el idioma del documento.",
    index: "index.es.html",
    feed: "feed.es.xml",
    policy: "correcciones.html",
    other_index: "index.html",
    other_name: "English",
    report: "Informar un error",
    recorded: "La colección registró la versión más nueva el",
    approved: "Revisado y publicado el",
    earlier: "Pasaje anterior",
    later: "Pasaje posterior",
    version_of: "versión registrada el",
    between: "Versiones registradas entre estas dos que no se comparan aquí",
    related: "Caso público relacionado",
    connection: "fuente de la conexión",
    correction: "Corrección",
    retraction: "Retiro",
    retracted: "Esta entrada fue retirada.",
    empty: "Todavía no hay entradas.",
};

impl Lang {
    fn words(self) -> &'static Words {
        match self {
            Lang::En => &EN,
            Lang::Es => &ES,
        }
    }

    fn pick(self, text: &Bi) -> &str {
        match self {
            Lang::En => &text.en,
            Lang::Es => &text.es,
        }
    }

    fn class(self, class: ChangeClass) -> &'static str {
        let (en, es) = match class {
            ChangeClass::Added => ("added", "añadido"),
            ChangeClass::Removed => ("removed", "eliminado"),
            ChangeClass::Softened => ("softened", "debilitado"),
            ChangeClass::Strengthened => ("strengthened", "reforzado"),
            ChangeClass::RewordedOnly => ("reworded only", "solo cambia la redacción"),
        };
        match self {
            Lang::En => en,
            Lang::Es => es,
        }
    }
}

/// Escape for XML and HTML, and drop characters XML does not allow.
fn esc(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            '\t' | '\n' => out.push(c),
            c if c < ' ' || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}

fn title(lang: Lang, p: &Published) -> String {
    let w = lang.words();
    let e = &p.entry;
    let base = format!("{} · {}", e.doc_id, lang.pick(&e.tag_label));
    if p.retracted() {
        format!("{base}: {}", w.retraction)
    } else {
        format!("{base}: {}", lang.class(p.class()))
    }
}

fn note(lang: Lang, c: &Correction) -> String {
    let w = lang.words();
    let kind = match c.kind {
        CorrectionKind::Correction => w.correction,
        CorrectionKind::Retraction => w.retraction,
    };
    format!(
        "<p class=\"note\"><strong>{kind} ({}):</strong> {}</p>\n",
        esc(&c.date),
        esc(lang.pick(&c.note))
    )
}

/// The body of one entry, used by the page and by the feed.
fn body(lang: Lang, p: &Published) -> String {
    let w = lang.words();
    let e = &p.entry;
    let mut out = String::new();
    if p.retracted() {
        out.push_str(&format!("<p><strong>{}</strong></p>\n", w.retracted));
    } else {
        out.push_str(&format!("<p>{}</p>\n", esc(lang.pick(p.summary()))));
    }
    for c in &p.corrections {
        out.push_str(&note(lang, c));
    }
    out.push_str(&format!(
        "<p>{} {}. {} {}.</p>\n<ul>\n",
        w.recorded,
        esc(&e.to.version.date),
        w.approved,
        esc(&e.published_on)
    ));
    for side in [&e.from, &e.to] {
        out.push_str(&format!(
            "<li><a href=\"{}\">{} {}</a> (commit <code>{}</code>, SHA-256 <code>{}</code>)</li>\n",
            esc(&side.url),
            w.version_of,
            esc(&side.version.date),
            esc(&side.version.commit),
            esc(&side.version.sha256)
        ));
    }
    out.push_str("</ul>\n");
    if e.versions_between > 0 {
        out.push_str(&format!("<p>{}: {}.</p>\n", w.between, e.versions_between));
    }
    if !p.retracted() {
        for (label, passage) in [(w.earlier, &e.before), (w.later, &e.after)] {
            if let Some(passage) = passage {
                out.push_str(&format!(
                    "<p>{label}:</p>\n<blockquote>{}</blockquote>\n",
                    esc(passage)
                ));
            }
        }
        if let Some(case) = &e.related_case {
            out.push_str(&format!(
                "<p>{}: {} (<code>cases/public/{}.yaml</code>; <a href=\"{}\">{}</a>)</p>\n",
                w.related,
                esc(&case.title),
                esc(&case.slug),
                esc(&case.source_url),
                w.connection
            ));
        }
    }
    out
}

/// Newest recorded change first.
fn ordered(entries: &BTreeMap<String, Published>) -> Vec<&Published> {
    let mut list: Vec<&Published> = entries.values().collect();
    list.sort_by(|a, b| {
        b.entry
            .to
            .version
            .date
            .cmp(&a.entry.to.version.date)
            .then_with(|| a.entry.id.cmp(&b.entry.id))
    });
    list
}

fn page(lang: Lang, config: &SiteConfig, heading: &str, content: &str) -> String {
    let w = lang.words();
    format!(
        "<!doctype html>\n<html lang=\"{code}\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{heading}</title>\n\
<link rel=\"alternate\" type=\"application/atom+xml\" href=\"{feed}\" title=\"{title}\">\n\
<style>body{{font-family:system-ui,sans-serif;max-width:44rem;margin:0 auto;padding:1rem;line-height:1.5}}\
blockquote{{border-left:3px solid #888;margin-left:0;padding-left:1rem;white-space:pre-wrap}}\
code{{word-break:break-all}}article{{border-top:1px solid #ccc}}.note{{border:1px solid #888;padding:.5rem}}</style>\n\
</head>\n<body>\n<nav><a href=\"{index}\">{title}</a> · <a href=\"{feed}\">Atom</a> · \
<a href=\"{policy}\">{policy_name}</a> · <a href=\"{other}\">{other_name}</a> · \
<a href=\"{contact}\">{report}</a></nav>\n<h1>{heading}</h1>\n{content}</body>\n</html>\n",
        code = w.code,
        heading = esc(heading),
        feed = w.feed,
        title = w.title,
        index = w.index,
        policy = w.policy,
        policy_name = match lang {
            Lang::En => "Correction policy",
            Lang::Es => "Política de correcciones",
        },
        other = w.other_index,
        other_name = w.other_name,
        contact = esc(&config.contact),
        report = w.report,
    )
}

fn index(lang: Lang, config: &SiteConfig, entries: &BTreeMap<String, Published>) -> String {
    let w = lang.words();
    let mut content = format!("<p>{}</p>\n", w.intro);
    if entries.is_empty() {
        content.push_str(&format!("<p>{}</p>\n", w.empty));
    }
    for p in ordered(entries) {
        content.push_str(&format!(
            "<article id=\"c{}\">\n<h2>{}</h2>\n{}</article>\n",
            esc(&p.entry.id),
            esc(&title(lang, p)),
            body(lang, p)
        ));
    }
    page(lang, config, w.title, &content)
}

fn feed(lang: Lang, config: &SiteConfig, entries: &BTreeMap<String, Published>) -> String {
    let w = lang.words();
    let updated = entries
        .values()
        .map(Published::updated)
        .max()
        .unwrap_or("1970-01-01");
    let site = esc(&config.site_url);
    let mut out = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<feed xmlns=\"http://www.w3.org/2005/Atom\" xml:lang=\"{code}\">\n\
<id>{site}/{file}</id>\n<title>Nancy: {title}</title>\n<subtitle>{intro}</subtitle>\n\
<updated>{updated}T00:00:00Z</updated>\n<author><name>Nancy</name></author>\n\
<link rel=\"self\" href=\"{site}/{file}\"/>\n<link rel=\"alternate\" href=\"{site}/{index}\"/>\n",
        code = w.code,
        file = w.feed,
        title = w.title,
        intro = esc(w.intro),
        index = w.index,
    );
    for p in ordered(entries) {
        out.push_str(&format!(
            "<entry>\n<id>urn:nancy:claims:{id}:{code}</id>\n<title>{title}</title>\n\
<published>{published}T00:00:00Z</published>\n<updated>{updated}T00:00:00Z</updated>\n\
<link rel=\"alternate\" href=\"{site}/{index}#c{id}\"/>\n<content type=\"html\">{content}</content>\n</entry>\n",
            id = esc(&p.entry.id),
            code = w.code,
            title = esc(&title(lang, p)),
            published = esc(&p.entry.published_on),
            updated = esc(p.updated()),
            index = w.index,
            content = esc(&body(lang, p)),
        ));
    }
    out.push_str("</feed>\n");
    out
}

/// The small part of Markdown the policy uses: headings, paragraphs and one-level lists.
fn markdown(text: &str) -> String {
    let mut out = String::new();
    let mut list = "";
    for line in text.lines() {
        let numbered = line
            .split_once(". ")
            .filter(|(n, _)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        let (kind, item) = if let Some(item) = line.strip_prefix("- ") {
            ("ul", item)
        } else if let Some((_, item)) = numbered {
            ("ol", item)
        } else {
            ("", line)
        };
        if kind != list {
            if !list.is_empty() {
                out.push_str(&format!("</{list}>\n"));
            }
            if !kind.is_empty() {
                out.push_str(&format!("<{kind}>\n"));
            }
            list = kind;
        }
        if !kind.is_empty() {
            out.push_str(&format!("<li>{}</li>\n", esc(item)));
        } else if let Some(heading) = line.strip_prefix("## ") {
            out.push_str(&format!("<h2>{}</h2>\n", esc(heading)));
        } else if !(line.is_empty() || line.starts_with("# ") || line.starts_with("<!--")) {
            out.push_str(&format!("<p>{}</p>\n", esc(line)));
        }
    }
    if !list.is_empty() {
        out.push_str(&format!("</{list}>\n"));
    }
    out
}

fn policy(lang: Lang, config: &SiteConfig, entries: &BTreeMap<String, Published>) -> String {
    let (text, heading, log, none) = match lang {
        Lang::En => (
            POLICY_EN,
            "Correction policy",
            "Corrections made",
            "None so far.",
        ),
        Lang::Es => (
            POLICY_ES,
            "Política de correcciones",
            "Correcciones hechas",
            "Ninguna hasta ahora.",
        ),
    };
    let w = lang.words();
    let mut content = markdown(text);
    content.push_str(&format!(
        "<p><a href=\"{}\">{}</a></p>\n<h2>{log}</h2>\n",
        esc(&config.contact),
        w.report
    ));
    let mut made: Vec<(&Correction, &Published)> = entries
        .values()
        .flat_map(|p| p.corrections.iter().map(move |c| (c, p)))
        .collect();
    made.sort_by(|a, b| {
        (&b.0.date, &a.0.entry_id, a.0.number).cmp(&(&a.0.date, &b.0.entry_id, b.0.number))
    });
    if made.is_empty() {
        content.push_str(&format!("<p>{none}</p>\n"));
    }
    for (c, p) in made {
        content.push_str(&format!(
            "<p><a href=\"{}#c{}\">{}</a></p>\n{}",
            w.index,
            esc(&c.entry_id),
            esc(&title(lang, p)),
            note(lang, c)
        ));
    }
    page(lang, config, heading, &content)
}

/// Every file of the site, as (name, content).
pub fn render(
    config: &SiteConfig,
    entries: &BTreeMap<String, Published>,
) -> Vec<(&'static str, String)> {
    let mut out = Vec::new();
    for lang in [Lang::En, Lang::Es] {
        let w = lang.words();
        out.push((w.index, index(lang, config, entries)));
        out.push((w.feed, feed(lang, config, entries)));
        out.push((w.policy, policy(lang, config, entries)));
    }
    out
}
