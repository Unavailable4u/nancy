// SPDX-License-Identifier: AGPL-3.0-or-later
//! The CSV the reviewers work in. A hand-written reader and writer, because the review file is a
//! fixed shape and a dependency would have to be vetted against the red-line allow list for a
//! hundred lines of code.
//!
//! Two things matter more than the format itself.
//!
//! **Formula injection.** The cells hold passages of other people's text, and the file is opened in
//! a spreadsheet. A passage that begins with `=`, `+`, `-` or `@` (a list item beginning with a dash
//! is common in a policy) can run as a formula. The writer therefore puts a single quote in front of
//! any cell that starts with one of those, or with a tab or carriage return, and the reader takes
//! it off again. The pair is exact: [`parse`] of [`write_row`] returns the cell that went in.
//!
//! **Locale.** Spreadsheet programs set to Spanish, and several other locales, save a CSV with `;`
//! between cells. The reader looks at the header line and accepts either `,` or `;`. It also drops
//! the byte-order mark that "CSV UTF-8" adds. The writer always uses `,`.

use std::fmt;

/// The largest CSV file read.
pub const MAX_CSV_BYTES: usize = 16 * 1024 * 1024;

fn is_dangerous_start(c: char) -> bool {
    matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r')
}

/// Does this cell start with a dangerous character, possibly after a run of single quotes? The
/// writer guards such a cell by putting one more quote in front. Counting the whole run is what
/// makes the reader's decision the exact inverse: a cell that really begins with `'-` is written
/// `''-` and read back as `'-`, and a cell that begins with `'abc` is never touched.
fn needs_guard(cell: &str) -> bool {
    let rest = cell.trim_start_matches('\'');
    rest.chars().next().is_some_and(is_dangerous_start)
}

/// A cell as it is written: guarded, then quoted if it needs to be.
fn encode(cell: &str) -> String {
    let guarded = if needs_guard(cell) {
        format!("'{cell}")
    } else {
        cell.to_string()
    };
    // A leading byte-order mark is quoted too: the reader drops one at the very start of a file,
    // and a quoted cell is never mistaken for it.
    if guarded.contains([',', '"', '\n', '\r', ';']) || guarded.starts_with('\u{feff}') {
        format!("\"{}\"", guarded.replace('"', "\"\""))
    } else {
        guarded
    }
}

/// A cell as it was read: the guard quote taken off.
fn decode(cell: String) -> String {
    match cell.strip_prefix('\'') {
        Some(rest) if needs_guard(rest) => rest.to_string(),
        _ => cell,
    }
}

/// Append one row, ending in a newline.
pub fn write_row(out: &mut String, cells: &[&str]) {
    let line: Vec<String> = cells.iter().map(|cell| encode(cell)).collect();
    out.push_str(&line.join(","));
    out.push('\n');
}

/// Why a CSV could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvError {
    /// 1-based line where the problem is.
    pub line: usize,
    pub message: &'static str,
}

impl fmt::Display for CsvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.message)
    }
}

impl std::error::Error for CsvError {}

/// One parsed row with the line it started on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub line: usize,
    pub cells: Vec<String>,
}

/// Read a whole CSV. Blank lines are skipped. The delimiter is `,` unless the header line has a `;`
/// and no `,`.
pub fn parse(text: &str) -> Result<Vec<Row>, CsvError> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let header = text.lines().next().unwrap_or("");
    let delimiter = if header.contains(';') && !header.contains(',') {
        ';'
    } else {
        ','
    };

    let mut rows = Vec::new();
    let mut cells: Vec<String> = Vec::new();
    let mut cell = String::new();
    let mut quoted = false; // inside a quoted cell
    let mut was_quoted = false; // this cell started with a quote
    let mut line = 1;
    let mut row_line = 1;
    let mut chars = text.chars().peekable();

    let end_cell = |cells: &mut Vec<String>, cell: &mut String, was_quoted: &mut bool| {
        cells.push(decode(std::mem::take(cell)));
        *was_quoted = false;
    };

    while let Some(c) = chars.next() {
        if quoted {
            match c {
                '"' if chars.peek() == Some(&'"') => {
                    chars.next();
                    cell.push('"');
                }
                '"' => quoted = false,
                '\n' => {
                    line += 1;
                    cell.push('\n');
                }
                other => cell.push(other),
            }
            continue;
        }
        match c {
            '"' if cell.is_empty() && !was_quoted => {
                quoted = true;
                was_quoted = true;
            }
            '"' => {
                return Err(CsvError {
                    line,
                    message: "a quote inside a cell that does not start with one",
                })
            }
            c if c == delimiter => end_cell(&mut cells, &mut cell, &mut was_quoted),
            '\r' if chars.peek() == Some(&'\n') => {}
            '\n' => {
                end_cell(&mut cells, &mut cell, &mut was_quoted);
                if !(cells.len() == 1 && cells[0].is_empty()) {
                    rows.push(Row {
                        line: row_line,
                        cells: std::mem::take(&mut cells),
                    });
                } else {
                    cells.clear();
                }
                line += 1;
                row_line = line;
            }
            other => {
                if was_quoted {
                    return Err(CsvError {
                        line,
                        message: "text after the closing quote of a cell",
                    });
                }
                cell.push(other);
            }
        }
    }
    if quoted {
        return Err(CsvError {
            line: row_line,
            message: "a quoted cell is never closed",
        });
    }
    if !cell.is_empty() || was_quoted || !cells.is_empty() {
        end_cell(&mut cells, &mut cell, &mut was_quoted);
        rows.push(Row {
            line: row_line,
            cells,
        });
    }
    Ok(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(cells: &[&str]) -> Vec<String> {
        let mut out = String::new();
        write_row(&mut out, cells);
        let rows = parse(&out).unwrap();
        assert_eq!(rows.len(), 1, "{out:?}");
        rows[0].cells.clone()
    }

    #[test]
    fn plain_and_awkward_cells_survive_a_round_trip() {
        let cells = [
            "plain",
            "with, comma",
            "with \"quotes\"",
            "two\nlines",
            "semi;colon",
            "",
            "ünïcode — y acentos",
        ];
        assert_eq!(round_trip(&cells), cells);
    }

    #[test]
    fn a_cell_that_would_run_as_a_formula_is_guarded_and_restored() {
        let mut out = String::new();
        write_row(
            &mut out,
            &["=1+1", "-list item", "+x", "@y", "\tz", "'-odd", "'plain"],
        );
        assert_eq!(out, "'=1+1,'-list item,'+x,'@y,'\tz,''-odd,'plain\n");
        let back = parse(&out).unwrap();
        assert_eq!(
            back[0].cells,
            ["=1+1", "-list item", "+x", "@y", "\tz", "'-odd", "'plain"]
        );
    }

    #[test]
    fn a_dash_in_the_middle_is_left_alone() {
        let mut out = String::new();
        write_row(&mut out, &["a-b", "x=y"]);
        assert_eq!(out, "a-b,x=y\n");
    }

    #[test]
    fn the_reader_accepts_semicolons_crlf_and_a_byte_order_mark() {
        let text = "\u{feff}a;b;c\r\n1;\"x;y\";3\r\n\r\n4;5;6";
        let rows = parse(text).unwrap();
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[1].cells, ["1", "x;y", "3"]);
        assert_eq!(rows[2].cells, ["4", "5", "6"]);
        assert_eq!(rows[2].line, 4);
    }

    #[test]
    fn a_cell_that_starts_with_a_byte_order_mark_is_not_eaten() {
        assert_eq!(round_trip(&["\u{feff}", "x"]), ["\u{feff}", "x"]);
        assert_eq!(round_trip(&["\u{feff}text"]), ["\u{feff}text"]);
    }

    #[test]
    fn a_trailing_empty_cell_is_kept() {
        let rows = parse("a,b,c\n1,2,\n").unwrap();
        assert_eq!(rows[1].cells, ["1", "2", ""]);
    }

    #[test]
    fn malformed_files_are_refused_with_a_line_number() {
        assert_eq!(
            parse("a,b\n\"never closed,2\n").unwrap_err().message,
            "a quoted cell is never closed"
        );
        assert_eq!(parse("a,b\nx\"y,2\n").unwrap_err().line, 2);
        assert_eq!(
            parse("a,b\n\"x\"y,2\n").unwrap_err().message,
            "text after the closing quote of a cell"
        );
    }

    mod props {
        use proptest::prelude::*;

        use super::*;

        proptest! {
            #[test]
            fn every_cell_round_trips(cells in proptest::collection::vec(".{0,40}", 1..6)) {
                // A row of one empty cell is a blank line, which the reader skips by design.
                prop_assume!(!(cells.len() == 1 && cells[0].is_empty()));
                let refs: Vec<&str> = cells.iter().map(String::as_str).collect();
                let mut out = String::new();
                write_row(&mut out, &refs);
                let rows = parse(&out).unwrap();
                prop_assert_eq!(rows.len(), 1);
                prop_assert_eq!(&rows[0].cells, &cells);
            }
        }
    }
}
