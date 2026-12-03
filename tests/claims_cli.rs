// SPDX-License-Identifier: AGPL-3.0-or-later
//! `nancy claims ...` end to end (Patch 16): a real git repository, the compiled binary.
//!
//! Every policy here is invented. Needs `git` and `bash`; nothing uses the network.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use sha2::{Digest, Sha256};

const DOC: &str = "Example (Test)/Privacy Policy";
const OLD: &str = "We do not sell your data.\nData is anonymised before research.\n";
const NEW: &str = "We do not sell your data, except to <partners> & friends.\n";

fn git(repo: &Path, date: &str, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(repo)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
        .args(["-c", "commit.gpgsign=false"])
        .args(args)
        .env("GIT_AUTHOR_DATE", format!("{date}T12:00:00Z"))
        .env("GIT_COMMITTER_DATE", format!("{date}T12:00:00Z"))
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn nancy(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_nancy"))
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .args(args)
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

/// A published tags file for one version, in the shape `nancy tagging publish` writes.
fn tags(path: &Path, policy: &str, quotes: &[(&str, &str)]) {
    let sha: String = Sha256::digest(policy.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let tags: Vec<_> = quotes
        .iter()
        .map(|(tag, quote)| {
            let start = policy[..policy.find(quote).unwrap()].chars().count();
            serde_json::json!({"doc_id": DOC, "text_sha256": sha, "tag": tag, "start": start,
                "end": start + quote.chars().count(), "quote": quote, "reviewers": ["lawyer"]})
        })
        .collect();
    let file = serde_json::json!({"format": "nancy-clause-tags", "format_version": 1,
        "documents": [{"doc_id": DOC, "text_sha256": sha, "fully_reviewed": true}],
        "tags": tags});
    fs::write(path, file.to_string()).unwrap();
}

struct Workspace {
    dir: tempfile::TempDir,
}

impl Workspace {
    fn new() -> Workspace {
        let ws = Workspace {
            dir: tempfile::tempdir().unwrap(),
        };
        let repo = ws.path("versions");
        let file = repo.join(format!("{DOC}.md"));
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        git(&repo, "2026-01-01", &["init", "-q"]);
        for (date, policy) in [("2026-01-01", OLD), ("2026-02-01", NEW)] {
            fs::write(&file, policy).unwrap();
            git(&repo, date, &["add", "-A"]);
            git(&repo, date, &["commit", "-q", "--no-verify", "-m", date]);
        }
        tags(
            &ws.path("old.json"),
            OLD,
            &[
                ("sale_or_sharing", "We do not sell your data."),
                ("anonymisation_claim", "Data is anonymised before research."),
            ],
        );
        tags(
            &ws.path("new.json"),
            NEW,
            &[("sale_or_sharing", "We do not sell your data")],
        );
        ws
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn p(&self, name: &str) -> String {
        self.path(name).to_string_lossy().into_owned()
    }

    fn draft(&self, extra: &[&str]) -> Output {
        let (repo, drafts) = (self.p("versions"), self.p("drafts"));
        let mut args = vec!["claims", "draft", "--versions-repo", &repo, "--doc", DOC];
        args.extend(["--drafts", &drafts]);
        args.extend(extra);
        nancy(&args)
    }

    /// Draft and export, then fill the reviewer's cells of the row for `tag`.
    fn reviewed(&self, rows: &[(&str, &str)]) -> String {
        let (old, new) = (self.p("old.json"), self.p("new.json"));
        let drafted = self.draft(&["--tags", &old, "--tags", &new]);
        assert!(drafted.status.success(), "{}", text(&drafted));
        let exported = nancy(&[
            "claims",
            "review-export",
            "--drafts",
            &self.p("drafts"),
            "--out",
            &self.p("blank.csv"),
        ]);
        assert!(exported.status.success(), "{}", text(&exported));
        let mut csv = fs::read_to_string(self.path("blank.csv")).unwrap();
        for (tag, cells) in rows {
            let at = csv.find(&format!(",{tag},")).unwrap();
            let end = at + csv[at..].find(",,,,,,,\n").unwrap();
            csv.replace_range(end..end + 8, &format!(",{cells}\n"));
        }
        fs::write(self.path("review.csv"), &csv).unwrap();
        csv
    }

    fn approve(&self) -> Output {
        nancy(&[
            "claims",
            "approve",
            "--review",
            &self.p("review.csv"),
            "--drafts",
            &self.p("drafts"),
            "--versions-repo",
            &self.p("versions"),
            "--versions-url",
            "https://example.invalid/versions",
            "--entries",
            &self.p("entries"),
            "--date",
            "2026-02-02",
        ])
    }

    fn build(&self) -> Output {
        nancy(&[
            "claims",
            "build",
            "--entries",
            &self.p("entries"),
            "--out",
            &self.p("site"),
            "--site-url",
            "https://example.invalid/feed",
            "--contact",
            "mailto:fix@example.invalid",
        ])
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.path("entries"))
            .map(|d| {
                d.map(|e| e.unwrap().file_name().into_string().unwrap())
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    fn site(&self, name: &str) -> String {
        fs::read_to_string(self.path("site").join(name)).unwrap()
    }
}

const SOFTENED: &str = "publish,softened,An exception is now stated.,Ahora se indica una excepción.,emotiv-insight-neural-data,https://example.invalid/report,lawyer";

#[test]
fn only_reviewed_changes_are_published_with_exact_versions_in_both_languages() {
    let ws = Workspace::new();
    ws.reviewed(&[("sale_or_sharing", SOFTENED)]);
    let approved = ws.approve();
    assert!(approved.status.success(), "{}", text(&approved));
    assert!(text(&approved).contains("1 entries approved"));
    assert!(text(&approved).contains("1 awaiting a decision"));
    assert_eq!(ws.entries().len(), 1);
    // A second run publishes nothing twice.
    assert!(text(&ws.approve()).contains("1 already published"));

    let built = ws.build();
    assert!(built.status.success(), "{}", text(&built));
    let en = ws.site("feed.en.xml");
    assert!(en.contains("An exception is now stated."));
    assert!(en.contains("/blob/"));
    assert!(en.contains("Example%20%28Test%29/Privacy%20Policy.md"));
    assert!(en.contains("emotiv-insight-neural-data"));
    // The removed anonymisation sentence was not reviewed, so it is nowhere.
    assert!(!en.contains("anonymised before research"));
    assert!(ws
        .site("feed.es.xml")
        .contains("Ahora se indica una excepción."));
    // Policy text cannot add markup.
    let page = ws.site("index.html");
    assert!(page.contains("&lt;partners&gt; &amp; friends"));
    assert!(!page.contains("<partners>"));
    assert!(ws.site("corrections.html").contains("What we do"));
    assert!(ws.site("correcciones.html").contains("Qué hacemos"));

    let first = ws.site("feed.en.xml");
    ws.build();
    assert_eq!(first, ws.site("feed.en.xml"), "the build is not repeatable");
}

#[test]
fn a_correction_is_added_beside_the_entry_and_a_retraction_withdraws_it() {
    let ws = Workspace::new();
    ws.reviewed(&[("sale_or_sharing", SOFTENED)]);
    ws.approve();
    let name = ws.entries()[0].clone();
    let id = name.trim_end_matches(".json").to_string();
    let original = fs::read(ws.path("entries").join(&name)).unwrap();
    let correct = |extra: &[&str]| {
        let entries = ws.p("entries");
        let mut args = vec!["claims", "correct", "--entries", &entries, "--id", &id];
        args.extend(["--note-en", "Wrong.", "--note-es", "Mal."]);
        args.extend(["--role", "lawyer", "--date", "2026-02-03"]);
        args.extend(extra);
        nancy(&args)
    };
    assert!(!correct(&["--summary-en", "Only English."]).status.success());
    let fixed = correct(&["--class", "reworded_only"]);
    assert!(fixed.status.success(), "{}", text(&fixed));
    assert!(correct(&["--retract"]).status.success());
    assert!(
        !correct(&[]).status.success(),
        "nothing follows a retraction"
    );
    assert_eq!(original, fs::read(ws.path("entries").join(&name)).unwrap());

    assert!(ws.build().status.success());
    let en = ws.site("feed.en.xml");
    assert!(en.contains("This entry was retracted."));
    assert!(!en.contains("An exception is now stated."));
    assert!(en.contains("<updated>2026-02-03T00:00:00Z</updated>"));
    assert!(ws.site("corrections.html").contains("Wrong."));
}

#[test]
fn bad_rows_and_edits_publish_nothing() {
    let ws = Workspace::new();
    let good = ws.reviewed(&[("sale_or_sharing", SOFTENED)]);
    for (from, to, want) in [
        (
            "except to <partners>",
            "except to <nobody>",
            "not to be edited",
        ),
        (",softened,", ",added,", "class must be"),
        ("An exception", "They quietly added an exception", "not why"),
        (",lawyer", ",system", "reviewer_role"),
        (
            "emotiv-insight-neural-data",
            "no-such-case",
            "not a public case",
        ),
        (
            "https://example.invalid/report",
            "",
            "documents the connection",
        ),
    ] {
        assert!(good.contains(from), "{from}");
        fs::write(ws.path("review.csv"), good.replace(from, to)).unwrap();
        let output = ws.approve();
        assert!(!output.status.success(), "{from} -> {to}");
        assert!(text(&output).contains(want), "{want}: {}", text(&output));
        assert!(ws.entries().is_empty());
    }
}

#[test]
fn an_edited_entry_is_refused_by_the_build() {
    let ws = Workspace::new();
    ws.reviewed(&[("sale_or_sharing", SOFTENED)]);
    ws.approve();
    let path = ws.path("entries").join(&ws.entries()[0]);
    let json = fs::read_to_string(&path).unwrap();
    fs::write(&path, json.replace("friends", "anyone")).unwrap();
    let output = ws.build();
    assert!(!output.status.success());
    assert!(text(&output).contains("edited after approval"));
}

#[test]
fn a_version_whose_tags_were_not_reviewed_cannot_be_compared() {
    let ws = Workspace::new();
    let old = ws.p("old.json");
    let refused = ws.draft(&["--tags", &old]);
    assert!(!refused.status.success());
    assert!(text(&refused).contains("not listed as fully reviewed"));
    let contradicted = ws.draft(&["--tags", &old, "--no-tags", "before"]);
    assert!(!contradicted.status.success());
    let declared = ws.draft(&["--tags", &old, "--no-tags", "after"]);
    assert!(declared.status.success(), "{}", text(&declared));
    assert!(text(&declared).contains("2 changes"));
}

#[test]
fn the_demo_runs() {
    let output = Command::new("bash")
        .arg("examples/claims_demo.sh")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .env("NANCY", env!("CARGO_BIN_EXE_nancy"))
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", text(&output));
    assert!(text(&output).contains("PASS:"));
}
