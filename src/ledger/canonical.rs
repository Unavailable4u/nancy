// SPDX-License-Identifier: AGPL-3.0-or-later
//! Canonical JSON, version 1 (ADR-0003).
//!
//! Every ledger hash is taken over canonical bytes, so two implementations that agree on these
//! bytes agree on every hash. The rules are small on purpose:
//!
//! * UTF-8, no whitespace between tokens;
//! * object keys sorted by their UTF-8 bytes (which is code point order);
//! * strings escaped as `\"`, `\\`, `\b`, `\f`, `\n`, `\r`, `\t`, and any other control character
//!   below U+0020 as `\u00xx` with lowercase hex; everything else is written as is;
//! * numbers are integers only, written in plain decimal, within +/- (2^53 - 1) so the output stays
//!   the same under RFC 8785 (JCS), the planned upgrade;
//! * no floats of any kind (`1.0` and `1e2` are floats), and no `NaN` or `Infinity`.
//!
//! Errors say what went wrong and how deep, never which key or value: a payload can be sensitive
//! (red line 11), and error text ends up in terminals and logs.

use std::fmt;

use serde_json::Value;

/// The largest integer magnitude accepted: 2^53 - 1, the biggest integer every JSON number
/// implementation, including JavaScript's, represents exactly.
pub const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// How deeply values may nest. Guards the recursion against hostile input.
pub const MAX_DEPTH: usize = 64;

/// Why a value cannot be written in canonical form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonError {
    /// A number with a fractional part or exponent, or one too large for an integer.
    Float,
    /// An integer outside +/- (2^53 - 1).
    IntegerOutOfRange,
    /// Nesting deeper than [`MAX_DEPTH`].
    TooDeep,
}

impl fmt::Display for CanonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CanonError::Float => {
                write!(
                    f,
                    "floating-point numbers are not allowed in canonical JSON (integers only)"
                )
            }
            CanonError::IntegerOutOfRange => {
                write!(
                    f,
                    "integer outside the range +/- (2^53 - 1) in canonical JSON"
                )
            }
            CanonError::TooDeep => {
                write!(
                    f,
                    "value nests deeper than {MAX_DEPTH} levels in canonical JSON"
                )
            }
        }
    }
}

impl std::error::Error for CanonError {}

/// The canonical bytes of `value`, without a trailing newline.
pub fn canonical(value: &Value) -> Result<Vec<u8>, CanonError> {
    let mut out = Vec::new();
    write_value(value, &mut out, 0)?;
    Ok(out)
}

fn write_value(value: &Value, out: &mut Vec<u8>, depth: usize) -> Result<(), CanonError> {
    if depth > MAX_DEPTH {
        return Err(CanonError::TooDeep);
    }
    match value {
        Value::Null => out.extend_from_slice(b"null"),
        Value::Bool(true) => out.extend_from_slice(b"true"),
        Value::Bool(false) => out.extend_from_slice(b"false"),
        Value::Number(number) => write_integer(number, out)?,
        Value::String(text) => write_string(text, out),
        Value::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_value(item, out, depth + 1)?;
            }
            out.push(b']');
        }
        Value::Object(map) => {
            // Sort explicitly. serde_json's `Map` is ordered only by accident of its features.
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
            out.push(b'{');
            for (index, (key, item)) in entries.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_string(key, out);
                out.push(b':');
                write_value(item, out, depth + 1)?;
            }
            out.push(b'}');
        }
    }
    Ok(())
}

fn write_integer(number: &serde_json::Number, out: &mut Vec<u8>) -> Result<(), CanonError> {
    if let Some(n) = number.as_i64() {
        if n.unsigned_abs() > MAX_SAFE_INTEGER.unsigned_abs() {
            return Err(CanonError::IntegerOutOfRange);
        }
        out.extend_from_slice(n.to_string().as_bytes());
        Ok(())
    } else if number.is_u64() {
        // Above i64::MAX, so certainly out of range.
        Err(CanonError::IntegerOutOfRange)
    } else {
        Err(CanonError::Float)
    }
}

fn write_string(text: &str, out: &mut Vec<u8>) {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push(b'"');
    for ch in text.chars() {
        match ch {
            '"' => out.extend_from_slice(b"\\\""),
            '\\' => out.extend_from_slice(b"\\\\"),
            '\u{08}' => out.extend_from_slice(b"\\b"),
            '\u{0c}' => out.extend_from_slice(b"\\f"),
            '\n' => out.extend_from_slice(b"\\n"),
            '\r' => out.extend_from_slice(b"\\r"),
            '\t' => out.extend_from_slice(b"\\t"),
            c if (c as u32) < 0x20 => {
                out.extend_from_slice(b"\\u00");
                out.push(HEX[(c as usize) >> 4]);
                out.push(HEX[(c as usize) & 0xf]);
            }
            c => {
                let mut buf = [0u8; 4];
                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
            }
        }
    }
    out.push(b'"');
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn canon_str(value: &Value) -> String {
        String::from_utf8(canonical(value).unwrap()).unwrap()
    }

    #[test]
    fn sorts_keys_and_drops_whitespace() {
        assert_eq!(
            canon_str(&json!({"b": 1, "a": [true, null, "x"]})),
            r#"{"a":[true,null,"x"],"b":1}"#
        );
    }

    #[test]
    fn escapes_controls_with_lowercase_hex() {
        assert_eq!(
            canon_str(&json!("a\u{1f}\u{7f}\n")),
            "\"a\\u001f\u{7f}\\n\""
        );
    }

    #[test]
    fn rejects_floats_even_when_whole() {
        let value: Value = serde_json::from_str("1.0").unwrap();
        assert_eq!(canonical(&value), Err(CanonError::Float));
        let value: Value = serde_json::from_str("1e2").unwrap();
        assert_eq!(canonical(&value), Err(CanonError::Float));
    }

    #[test]
    fn integer_range_is_the_safe_range() {
        assert!(canonical(&json!(MAX_SAFE_INTEGER)).is_ok());
        assert!(canonical(&json!(-MAX_SAFE_INTEGER)).is_ok());
        assert_eq!(
            canonical(&json!(MAX_SAFE_INTEGER + 1)),
            Err(CanonError::IntegerOutOfRange)
        );
        assert_eq!(
            canonical(&json!(u64::MAX)),
            Err(CanonError::IntegerOutOfRange)
        );
    }

    #[test]
    fn nesting_is_limited() {
        let mut value = json!(0);
        for _ in 0..=MAX_DEPTH {
            value = json!([value]);
        }
        assert_eq!(canonical(&value), Err(CanonError::TooDeep));
    }

    #[test]
    fn errors_do_not_echo_the_value() {
        let secret: Value = serde_json::from_str(r#"{"patient-name": 1.5}"#).unwrap();
        let message = canonical(&secret).unwrap_err().to_string();
        assert!(!message.contains("patient"));
        assert!(!message.contains("1.5"));
    }
}
