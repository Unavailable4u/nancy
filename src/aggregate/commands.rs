// SPDX-License-Identifier: AGPL-3.0-or-later
//! What `nancy aggregate ...` does, apart from reading the command line (Patch 18, ADR-0014).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::cases::loader::load_dir;
use crate::ledger::Ledger;
use crate::promotion::Gate;
use crate::regime::validate::validate_path;
use crate::shred::{KeyStore, PayloadStore};
use crate::taxonomy::build::CompiledTaxonomy;

use super::diff;
use super::report::{render, CaseRef, GapRow, Lang, RegimeInput, ReportInput};
use super::{count, release, Release, DEFAULT_K};

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("error: {message}");
    ExitCode::from(1)
}

fn read_release(path: &Path) -> Result<Release, String> {
    let text = fs::read_to_string(path)
        .map_err(|err| format!("cannot read {}: {}", path.display(), err.kind()))?;
    Release::from_json(&text).map_err(|err| format!("{}: {err}", path.display()))
}

/// `nancy aggregate build`: count, suppress, check against earlier releases, write one file.
///
/// Nothing is written when an earlier release would be undone by the new one. The file is a
/// release: counts with small cells hidden. The counts before suppression are never written.
#[allow(clippy::too_many_arguments)]
pub fn build(
    ledger_path: &Path,
    keys: &KeyStore,
    payloads: &PayloadStore,
    taxonomy: &CompiledTaxonomy,
    k: Option<u64>,
    previous: &[PathBuf],
    out: &Path,
) -> ExitCode {
    // The command line can raise k above the default and never lower it.
    let k = k.unwrap_or(DEFAULT_K).max(DEFAULT_K);
    let ledger = Ledger::open(ledger_path);
    let found = match Gate::new(&ledger, keys, payloads, taxonomy).records() {
        Ok(found) => found,
        Err(err) => return fail(err),
    };
    let counts = count(taxonomy, &found.records);
    let mut earlier = Vec::new();
    for path in previous {
        match read_release(path) {
            Ok(before) => earlier.push(before),
            Err(message) => return fail(message),
        }
    }
    let next = release(&counts, &taxonomy.version, k);

    let mut refused = false;
    for (path, before) in previous.iter().zip(&earlier) {
        for finding in diff::check(before, &next) {
            refused = true;
            eprintln!(
                "refused ({}): against {}: {}",
                finding.rule.as_str(),
                path.display(),
                finding.message
            );
        }
    }
    if refused {
        return fail("this release would reveal what an earlier one hides; nothing was written");
    }

    if let Err(err) = fs::write(out, next.to_json()) {
        return fail(format!("cannot write {}: {}", out.display(), err.kind()));
    }
    let (shown, hidden) = next.cell_counts();
    println!(
        "records counted: {} of {} promoted entries ({} shredded, {} not backed by a valid record of the gate)",
        found.records.len(),
        found.promoted,
        found.shredded,
        found.not_counted
    );
    println!(
        "k = {}; cells published: {shown}; cells withheld: {hidden}; total {}",
        next.k,
        if next.records.is_some() {
            "published"
        } else {
            "withheld (fewer than k records)"
        }
    );
    println!("wrote {}", out.display());
    if !next.publishable {
        println!(
            "DRAFT: k is a placeholder until Kamanau sets it (red line 5). Not for publication."
        );
    }
    ExitCode::SUCCESS
}

/// `nancy aggregate check`: the differencing check on two release files.
pub fn check(previous: &Path, next: &Path) -> ExitCode {
    let (before, after) = match (read_release(previous), read_release(next)) {
        (Ok(before), Ok(after)) => (before, after),
        (Err(message), _) | (_, Err(message)) => return fail(message),
    };
    let findings = diff::check(&before, &after);
    if findings.is_empty() {
        println!("differencing check: no problem found between the two releases");
        return ExitCode::SUCCESS;
    }
    for finding in &findings {
        eprintln!("refused ({}): {}", finding.rule.as_str(), finding.message);
    }
    eprintln!(
        "{} problem(s): publishing both would reveal what the first one hides",
        findings.len()
    );
    ExitCode::from(1)
}

/// `nancy aggregate report`: the report in both languages, from a release file.
pub fn report(
    release_path: &Path,
    taxonomy: &CompiledTaxonomy,
    regime_dir: &Path,
    taxonomy_dir: &Path,
    cases_dir: &Path,
    out: &Path,
) -> ExitCode {
    let release = match read_release(release_path) {
        Ok(release) => release,
        Err(message) => return fail(message),
    };
    if release.taxonomy_version != taxonomy.version {
        return fail(format!(
            "the release uses taxonomy version {} but the taxonomy is {}",
            release.taxonomy_version, taxonomy.version
        ));
    }
    if !release.no_cell_below_k() {
        return fail("the release publishes a count below its own k; no report was written");
    }

    let regime = {
        let checked = validate_path(regime_dir, taxonomy_dir);
        match checked.map {
            Some(map) if checked.issues.is_empty() => RegimeInput {
                rows_total: map.rows.len(),
                reviewed: map
                    .rows
                    .iter()
                    .filter(|row| row.review.is_reviewed())
                    .map(|row| GapRow {
                        row_id: row.id.clone(),
                        title: (row.title.en.clone(), row.title.es.clone()),
                        harm_types: row.harm_types.clone(),
                        gaps: row
                            .gaps
                            .iter()
                            .map(|gap| {
                                (
                                    gap.kind.as_str().to_string(),
                                    gap.text.en.clone(),
                                    gap.text.es.clone(),
                                )
                            })
                            .collect(),
                    })
                    .collect(),
            },
            _ => return fail("the regime map does not validate; run `nancy regime validate`"),
        }
    };

    let loaded = load_dir(cases_dir);
    if !loaded.issues.is_empty() {
        return fail("the public cases do not load; run `nancy cases validate`");
    }
    let mut cases: Vec<CaseRef> = loaded
        .cases
        .iter()
        .map(|loaded| CaseRef {
            slug: loaded.case.slug.clone().unwrap_or_default(),
            title: loaded.case.title.clone().unwrap_or_default(),
            jurisdiction: loaded.case.jurisdiction.clone().unwrap_or_default(),
            court_or_body: loaded.case.court_or_body.clone().unwrap_or_default(),
        })
        .collect();
    cases.sort_by(|a, b| a.slug.cmp(&b.slug));

    if let Err(err) = fs::create_dir_all(out) {
        return fail(format!("cannot create {}: {}", out.display(), err.kind()));
    }
    let input = ReportInput {
        release: &release,
        taxonomy,
        regime: &regime,
        cases: &cases,
    };
    for lang in [Lang::En, Lang::Es] {
        let name = if release.publishable {
            format!("report.{}.md", lang.code())
        } else {
            format!("report.draft.{}.md", lang.code())
        };
        let path = out.join(&name);
        if let Err(err) = fs::write(&path, render(&input, lang)) {
            return fail(format!("cannot write {}: {}", path.display(), err.kind()));
        }
        println!("wrote {}", path.display());
    }
    if !release.publishable {
        println!("DRAFT: k is a placeholder until Kamanau sets it. Not for publication.");
    }
    ExitCode::SUCCESS
}
