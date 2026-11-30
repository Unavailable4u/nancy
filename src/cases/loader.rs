// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loading a case directory from disk.
//!
//! Every `*.yaml` file in the directory is one case. Markdown files (the README and the coding
//! notes) and dotfiles are ignored; anything else is reported, because a misnamed case file
//! (`case.yml`, say) would otherwise be skipped without a word.
//!
//! Like the taxonomy loader, this one never stops at the first failure: it returns every case it
//! could read plus a list of [`Issue`]s.

use std::fs;
use std::path::Path;

use super::model::Case;
use crate::taxonomy::loader::short_message;
use crate::taxonomy::Issue;

/// A case together with the file it came from.
#[derive(Debug, Clone)]
pub struct LoadedCase {
    /// File name, for example `emotiv-insight-neural-data.yaml`.
    pub file_name: String,
    pub case: Case,
}

impl LoadedCase {
    /// The file name without its extension.
    pub fn file_stem(&self) -> &str {
        self.file_name
            .strip_suffix(".yaml")
            .unwrap_or(&self.file_name)
    }
}

/// Everything read from a case directory, plus the problems met while reading it.
#[derive(Debug, Default)]
pub struct Loaded {
    /// Cases that parsed, sorted by file name.
    pub cases: Vec<LoadedCase>,
    pub issues: Vec<Issue>,
}

/// Parse one case document. The error is one line with the parser's line and column.
pub fn parse_case(yaml: &str) -> Result<Case, String> {
    serde_saphyr::from_str::<Case>(yaml).map_err(|err| short_message(&err.to_string()))
}

/// Read a case directory.
pub fn load_dir(dir: &Path) -> Loaded {
    let mut loaded = Loaded::default();

    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            loaded.issues.push(Issue::new(
                dir.display().to_string(),
                format!("cannot read the case directory: {err}"),
            ));
            return loaded;
        }
    };

    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.') && !name.ends_with(".md"))
        .collect();
    names.sort();

    for name in names {
        if !name.ends_with(".yaml") {
            loaded.issues.push(Issue::new(
                name,
                "unexpected file (case files must end in .yaml, so this one would be ignored)",
            ));
            continue;
        }
        let text = match fs::read_to_string(dir.join(&name)) {
            Ok(text) => text,
            Err(err) => {
                loaded
                    .issues
                    .push(Issue::new(name, format!("cannot read file: {err}")));
                continue;
            }
        };
        match parse_case(&text) {
            Ok(case) => loaded.cases.push(LoadedCase {
                file_name: name,
                case,
            }),
            Err(message) => loaded.issues.push(Issue::new(name, message)),
        }
    }

    if loaded.cases.is_empty() && loaded.issues.is_empty() {
        loaded
            .issues
            .push(Issue::new(dir.display().to_string(), "no case files found"));
    }
    loaded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_error_is_one_line_with_position() {
        let err = parse_case("slug: a\ntitel: x\n").unwrap_err();
        assert!(err.starts_with("line 2 column 1:"), "{err}");
        assert!(err.contains("unknown field `titel`"), "{err}");
        assert!(!err.contains('\n'));
    }

    #[test]
    fn missing_directory_is_reported_not_panicked() {
        let loaded = load_dir(Path::new("/definitely/not/here"));
        assert_eq!(loaded.issues.len(), 1);
        assert!(loaded.cases.is_empty());
    }

    #[test]
    fn file_stem_strips_extension() {
        let loaded = LoadedCase {
            file_name: "a-case.yaml".into(),
            case: parse_case("slug: a-case\n").unwrap(),
        };
        assert_eq!(loaded.file_stem(), "a-case");
    }
}
