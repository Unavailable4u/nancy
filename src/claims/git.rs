// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading a local clone of the versions repository (Patch 16, step 1).
//!
//! The local `git` program is run to read history. Nothing is fetched: lazy fetching of a partial
//! clone is switched off, and no command used here talks to a remote.
//!
//! A version's date is the commit's **author date**, in UTC. It is the day the collection recorded
//! the text, not the day the company changed it.

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::tagging::text::{DocId, Document, MAX_TEXT_BYTES};

use super::is_commit_id;

/// One recorded version of one document.
#[derive(Debug, Clone)]
pub struct Version {
    pub commit: String,
    /// `YYYY-MM-DD`, UTC.
    pub date: String,
    pub document: Document,
}

pub struct VersionsRepo {
    dir: PathBuf,
}

/// The path of a document in the repository, matched literally (names may hold brackets).
fn pathspec(doc: &DocId) -> String {
    format!(":(literal){doc}.md")
}

impl VersionsRepo {
    pub fn open(dir: &Path) -> Result<VersionsRepo, String> {
        let repo = VersionsRepo {
            dir: dir.to_path_buf(),
        };
        repo.run(&["rev-parse", "--git-dir"])
            .map_err(|why| format!("{} is not a git repository: {why}", dir.display()))?;
        Ok(repo)
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let output = Command::new("git")
            .arg("-C")
            .arg(&self.dir)
            // A repository's own settings must not make a read run another program.
            .args(["--no-pager", "--no-replace-objects"])
            .args(["-c", "log.showSignature=false"])
            .args(args)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("TZ", "UTC")
            .output()
            .map_err(|err| format!("cannot run git: {err}"))?;
        if output.status.success() {
            Ok(output.stdout)
        } else {
            let message = String::from_utf8_lossy(&output.stderr);
            Err(message.lines().next().unwrap_or("git failed").to_string())
        }
    }

    fn lines(&self, args: &[&str]) -> Result<Vec<String>, String> {
        Ok(String::from_utf8_lossy(&self.run(args)?)
            .lines()
            .map(str::to_string)
            .collect())
    }

    /// The commits that recorded a version of `doc`, newest first, starting at `rev`.
    pub fn history(&self, doc: &DocId, rev: &str) -> Result<Vec<String>, String> {
        if rev.is_empty() || rev.starts_with('-') {
            return Err("a revision must not be empty or start with a dash".to_string());
        }
        let spec = format!("{rev}^{{commit}}");
        let start = self
            .lines(&["rev-parse", "--verify", "--end-of-options", &spec])
            .map_err(|why| format!("no such revision: {why}"))?
            .into_iter()
            .next()
            .filter(|id| is_commit_id(id))
            .ok_or("no such revision")?;
        let commits = self.lines(&["log", "--format=%H", &start, "--", &pathspec(doc)])?;
        if commits.is_empty() {
            return Err(format!("{doc} has no recorded version at {rev}"));
        }
        Ok(commits)
    }

    /// The text of `doc` as recorded by `commit`.
    pub fn version(&self, doc: &DocId, commit: &str) -> Result<Version, String> {
        if !is_commit_id(commit) {
            return Err("a commit id must be given in full".to_string());
        }
        let object = format!("{commit}:{doc}.md");
        let missing = |why: String| format!("{doc} is not in commit {commit}: {why}");
        let size: usize = self
            .lines(&["cat-file", "-s", &object])
            .map_err(missing)?
            .first()
            .and_then(|line| line.parse().ok())
            .ok_or("git did not give a size")?;
        if size > MAX_TEXT_BYTES {
            return Err(format!("{doc} at {commit} is larger than a policy"));
        }
        let raw = self.run(&["cat-file", "blob", &object]).map_err(missing)?;
        let document = Document::from_bytes(raw).map_err(|err| format!("{doc}: {err}"))?;
        let date = self
            .lines(&[
                "log",
                "-n",
                "1",
                "--format=%ad",
                "--date=format-local:%Y-%m-%d",
                commit,
                "--",
            ])?
            .into_iter()
            .next()
            .filter(|date| super::is_date(date))
            .ok_or("git did not give a date")?;
        Ok(Version {
            commit: commit.to_string(),
            date,
            document,
        })
    }
}
