// SPDX-License-Identifier: AGPL-3.0-or-later
//! `scripts/make-release.sh` end to end (Patch 20), on a throwaway repository made from the files
//! of this checkout. Skips if git, GNU tar or bash is missing.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(dir: &Path, program: &str, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NANCY", env!("CARGO_BIN_EXE_nancy"))
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "test")
        .env("GIT_AUTHOR_EMAIL", "test@example.invalid")
        .env("GIT_COMMITTER_NAME", "test")
        .env("GIT_COMMITTER_EMAIL", "test@example.invalid")
        .output()
        .unwrap()
}

fn ok(dir: &Path, program: &str, args: &[&str]) -> String {
    let out = run(dir, program, args);
    assert!(
        out.status.success(),
        "{program} {args:?}: {}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn tools_present() -> bool {
    let gnu_tar = Command::new("tar")
        .arg("--version")
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("GNU tar"));
    gnu_tar
        && ["git", "bash"]
            .iter()
            .all(|tool| Command::new(tool).arg("--version").output().is_ok())
}

/// Copy what the release is made from into a new repository with one commit.
fn throwaway_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo");
    fs::create_dir(&repo).unwrap();
    for item in [
        "Cargo.toml",
        "CITATION.cff",
        "LICENSE",
        "LICENSE-CONTENT",
        ".gitignore",
        "cases",
        "schemas",
        "taxonomy",
        "scripts",
    ] {
        copy(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join(item),
            &repo.join(item),
        );
    }
    ok(&repo, "git", &["init", "-q"]);
    ok(&repo, "git", &["add", "-A"]);
    ok(
        &repo,
        "git",
        &["commit", "-q", "-m", "synthetic release test"],
    );
    repo
}

fn copy(from: &Path, to: &Path) {
    if from.is_dir() {
        fs::create_dir_all(to).unwrap();
        for item in fs::read_dir(from).unwrap() {
            let item = item.unwrap();
            copy(&item.path(), &to.join(item.file_name()));
        }
    } else {
        fs::copy(from, to).unwrap();
    }
}

#[test]
fn the_release_is_repeatable_licensed_and_checksummed() {
    if !tools_present() {
        eprintln!("skipped: git, GNU tar or bash is missing");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let repo = throwaway_repo(dir.path());
    let (first, second) = (dir.path().join("one"), dir.path().join("two"));
    for out in [&first, &second] {
        ok(
            &repo,
            "bash",
            &["scripts/make-release.sh", out.to_str().unwrap()],
        );
    }
    let version = env!("CARGO_PKG_VERSION");
    let data = format!("nancy-data-{version}.tar.gz");
    let source = format!("nancy-{version}-source.tar.gz");
    for name in [data.as_str(), source.as_str(), "SHA256SUMS"] {
        assert_eq!(
            fs::read(first.join(name)).unwrap(),
            fs::read(second.join(name)).unwrap(),
            "{name} differs between two runs on one commit"
        );
    }
    ok(&first, "sha256sum", &["--quiet", "-c", "SHA256SUMS"]);

    let unpacked = dir.path().join("unpacked");
    fs::create_dir(&unpacked).unwrap();
    ok(
        &unpacked,
        "tar",
        &["-xzf", first.join(&data).to_str().unwrap()],
    );
    let top = unpacked.join(format!("nancy-data-{version}"));
    for wanted in [
        "README.md",
        "LICENSE-CONTENT",
        "CITATION.cff",
        "SHA256SUMS",
        "taxonomy/v0/VERSION",
        "schemas/case.schema.json",
        "built/schema/incident.schema.json",
        "cases/public/emotiv-insight-neural-data.yaml",
    ] {
        assert!(top.join(wanted).is_file(), "{wanted} is missing");
    }
    ok(&top, "sha256sum", &["--quiet", "-c", "SHA256SUMS"]);
}

#[test]
fn a_dirty_tree_or_a_used_output_folder_is_refused() {
    if !tools_present() {
        eprintln!("skipped: git, GNU tar or bash is missing");
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let repo = throwaway_repo(dir.path());
    let out = dir.path().join("out");

    fs::write(repo.join("cases/public/stray.yaml"), "not committed\n").unwrap();
    let refused = run(
        &repo,
        "bash",
        &["scripts/make-release.sh", out.to_str().unwrap()],
    );
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("working tree has changes"));
    assert!(!out.exists());
    fs::remove_file(repo.join("cases/public/stray.yaml")).unwrap();

    fs::create_dir(&out).unwrap();
    fs::write(out.join("old"), "an earlier release").unwrap();
    let refused = run(
        &repo,
        "bash",
        &["scripts/make-release.sh", out.to_str().unwrap()],
    );
    assert!(!refused.status.success());
    assert_eq!(fs::read_dir(&out).unwrap().count(), 1);
}
