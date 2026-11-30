// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loading a taxonomy directory from disk.
//!
//! Layout (see `taxonomy/v0/`):
//!
//! ```text
//! <root>/axes/<axis_id>.yaml   one axis per file
//! <root>/VERSION               e.g. 0.1.0
//! <root>/CHANGELOG.md
//! ```
//!
//! The loader never stops at the first failure. It returns everything it could read plus a list
//! of [`Issue`]s, so one run of `nancy taxonomy validate` shows all problems at once.

use std::error::Error;
use std::fmt;
use std::fs;
use std::path::Path;

use super::model::Axis;
use super::Issue;

/// Sub-directory of the taxonomy root that holds the axis files.
pub const AXES_DIR: &str = "axes";

/// A YAML syntax or shape error, with the parser's line and column in the message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError(String);

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl Error for ParseError {}

/// Parse one axis document.
///
/// Unknown keys, duplicate keys, wrong types and unknown enum values are all errors.
pub fn parse_axis(yaml: &str) -> Result<Axis, ParseError> {
    serde_saphyr::from_str::<Axis>(yaml).map_err(|err| ParseError(short_message(&err.to_string())))
}

/// The parser renders a multi-line snippet; keep only the first line (`line N column M: ...`).
/// Also used by the case loader.
pub(crate) fn short_message(rendered: &str) -> String {
    let first = rendered.lines().next().unwrap_or("").trim();
    first.strip_prefix("error: ").unwrap_or(first).to_string()
}

/// An axis together with the file it came from.
#[derive(Debug, Clone)]
pub struct LoadedAxis {
    /// File name, for example `harm_type.yaml`.
    pub file_name: String,
    pub axis: Axis,
}

impl LoadedAxis {
    /// The file name without its extension.
    pub fn file_stem(&self) -> &str {
        self.file_name
            .strip_suffix(".yaml")
            .unwrap_or(&self.file_name)
    }
}

/// Everything read from a taxonomy directory, plus the problems met while reading it.
#[derive(Debug, Default)]
pub struct Loaded {
    /// Trimmed contents of `VERSION`, if it could be read.
    pub version: Option<String>,
    pub changelog: Option<String>,
    /// Axes that parsed, sorted by file name.
    pub axes: Vec<LoadedAxis>,
    pub issues: Vec<Issue>,
}

/// Read a taxonomy directory.
pub fn load_dir(root: &Path) -> Loaded {
    let mut loaded = Loaded::default();

    if !root.is_dir() {
        loaded.issues.push(Issue::new(
            root.display().to_string(),
            "taxonomy directory not found (expected a folder with axes/, VERSION and CHANGELOG.md)",
        ));
        return loaded;
    }

    match fs::read_to_string(root.join("VERSION")) {
        Ok(text) => loaded.version = Some(text.trim().to_string()),
        Err(err) => loaded
            .issues
            .push(Issue::new("VERSION", format!("cannot read file: {err}"))),
    }
    match fs::read_to_string(root.join("CHANGELOG.md")) {
        Ok(text) => loaded.changelog = Some(text),
        Err(err) => loaded.issues.push(Issue::new(
            "CHANGELOG.md",
            format!("cannot read file: {err}"),
        )),
    }

    load_axes(&root.join(AXES_DIR), &mut loaded);
    loaded
}

fn load_axes(dir: &Path, loaded: &mut Loaded) {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(err) => {
            loaded.issues.push(Issue::new(
                AXES_DIR,
                format!("cannot read the axes folder: {err}"),
            ));
            return;
        }
    };

    let mut names: Vec<String> = entries
        .filter_map(Result::ok)
        .filter_map(|entry| entry.file_name().into_string().ok())
        // Dotfiles such as .gitkeep are not axis files.
        .filter(|name| !name.starts_with('.'))
        .collect();
    names.sort();

    for name in names {
        let path = dir.join(&name);
        if !name.ends_with(".yaml") {
            loaded.issues.push(Issue::new(
                name,
                "unexpected file in axes/ (axis files must end in .yaml, so this one would be ignored)",
            ));
            continue;
        }
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(err) => {
                loaded
                    .issues
                    .push(Issue::new(name, format!("cannot read file: {err}")));
                continue;
            }
        };
        match parse_axis(&text) {
            Ok(axis) => loaded.axes.push(LoadedAxis {
                file_name: name,
                axis,
            }),
            Err(err) => loaded.issues.push(Issue::new(name, err.to_string())),
        }
    }

    if loaded.axes.is_empty() && loaded.issues.is_empty() {
        loaded
            .issues
            .push(Issue::new(AXES_DIR, "no axis files found"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_error_is_one_line_with_position() {
        let err = parse_axis("id: a\nlabl: x\n").unwrap_err().to_string();
        assert!(err.starts_with("line 2 column 1:"), "{err}");
        assert!(err.contains("unknown field `labl`"), "{err}");
        assert!(!err.contains('\n'));
    }

    #[test]
    fn file_stem_strips_extension() {
        let loaded = LoadedAxis {
            file_name: "harm_type.yaml".into(),
            axis: parse_axis("id: harm_type\n").unwrap(),
        };
        assert_eq!(loaded.file_stem(), "harm_type");
    }

    #[test]
    fn missing_directory_is_reported_not_panicked() {
        let loaded = load_dir(Path::new("/definitely/not/here"));
        assert_eq!(loaded.issues.len(), 1);
        assert!(loaded.axes.is_empty());
    }
}
