//! Go-compatible JSON bytes and values. Raw strings can contain invalid UTF-8.
//! Quoted strings and serialized documents require different escaping.
//!
//! A protocol that forwards the input verbatim can use `decode::parse` and
//! its byte spans. A program that decodes into Go's `any` and re-encodes it
//! can use `normalize`. That path converts numbers to binary64, keeps the
//! last value of each duplicate key, sorts the keys and applies Go escaping.
//! Typed integers beyond 53 bits can lose precision on this path.
//!
//! ```rust
//! use go_compat_json::normalize;
//!
//! let input = br#"{"z":1,"a":"<","z":2.0}"#;
//! assert_eq!(normalize(input).as_deref(), Ok(r#"{"a":"\u003c","z":2}"#));
//! ```
#![no_std]

extern crate alloc;

pub mod decode;
mod float;
mod normalize;
#[cfg(feature = "structs")]
pub mod structure;
pub use float::float64;
pub use normalize::{marshal_ordered, marshal_sorted, normalize};

use alloc::{borrow::Cow, string::String, vec::Vec};

/// Extra escaping applied to an already encoded JSON document.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Escaping {
    /// Escape HTML delimiters only, preserving literal Unicode separators
    /// in the existing Celestia event representation.
    HtmlOnly,
    /// Go's `encoding/json.HTMLEscape`, including U+2028 and U+2029.
    Go,
}

impl Escaping {
    const fn replacement(self, c: char) -> Option<&'static str> {
        match c {
            '<' => Some("\\u003c"),
            '>' => Some("\\u003e"),
            '&' => Some("\\u0026"),
            '\u{2028}' if matches!(self, Self::Go) => Some("\\u2028"),
            '\u{2029}' if matches!(self, Self::Go) => Some("\\u2029"),
            _ => None,
        }
    }
}

/// Escape literal HTML-sensitive characters in a serialized document.
///
/// The caller supplies valid JSON. No parsing or reordering takes place.
/// An unchanged document retains its input buffer or borrow.
#[must_use]
pub fn escape_encoded<'a>(input: impl Into<Cow<'a, str>>, mode: Escaping) -> Cow<'a, str> {
    let json = input.into();
    let mut out = String::new();
    let mut start = 0;
    for (index, c) in json.char_indices() {
        if let Some(escaped) = mode.replacement(c) {
            if start == 0 {
                out.reserve(json.len());
            }
            out.push_str(&json[start..index]);
            out.push_str(escaped);
            start = index + c.len_utf8();
        }
    }
    if start == 0 {
        return json;
    }
    out.push_str(&json[start..]);
    Cow::Owned(out)
}

fn escape_char(c: char) -> Option<&'static str> {
    const CONTROL: [&str; 32] = [
        "\\u0000", "\\u0001", "\\u0002", "\\u0003", "\\u0004", "\\u0005", "\\u0006", "\\u0007",
        "\\b", "\\t", "\\n", "\\u000b", "\\f", "\\r", "\\u000e", "\\u000f", "\\u0010", "\\u0011",
        "\\u0012", "\\u0013", "\\u0014", "\\u0015", "\\u0016", "\\u0017", "\\u0018", "\\u0019",
        "\\u001a", "\\u001b", "\\u001c", "\\u001d", "\\u001e", "\\u001f",
    ];
    match c {
        '"' => Some("\\\""),
        '\\' => Some("\\\\"),
        '\0'..='\u{1f}' => Some(CONTROL[c as usize]),
        _ => Escaping::Go.replacement(c),
    }
}

enum Part<'a> {
    Literal(&'a str),
    Escape(&'static str),
}

fn quote(bytes: &[u8], invalid: &'static str, mut emit: impl FnMut(Part<'_>)) {
    emit(Part::Escape("\""));
    for chunk in bytes.utf8_chunks() {
        let text = chunk.valid();
        let mut start = 0;
        for (index, c) in text.char_indices() {
            if let Some(escaped) = escape_char(c) {
                if index != start {
                    emit(Part::Literal(&text[start..index]));
                }
                emit(Part::Escape(escaped));
                start = index + c.len_utf8();
            }
        }
        if start < text.len() {
            emit(Part::Literal(&text[start..]));
        }
        // Go consumes one invalid byte at a time, including truncated runes.
        for _ in chunk.invalid() {
            emit(Part::Escape(invalid));
        }
    }
    emit(Part::Escape("\""));
}

/// Number of bytes written by `encode_string`, including the quotes.
/// Applies the same escaping rules without allocating the encoded string.
/// Saturates at `usize::MAX` on overflow.
#[must_use]
pub fn encoded_string_len(bytes: &[u8]) -> usize {
    let mut len = 0usize;
    quote(bytes, "\\ufffd", |part| {
        let (Part::Literal(text) | Part::Escape(text)) = part;
        len = len.saturating_add(text.len());
    });
    len
}

/// Append Go's quoted JSON string to a byte buffer.
pub fn encode_string(out: &mut Vec<u8>, bytes: &[u8]) {
    encode_bytes(out, bytes, "\\ufffd");
}

/// Append a quoted string as it appears after Go decodes and marshals the
/// JSON again. Decoding turns each invalid byte's escape
/// into a literal replacement character. A literal backslash remains escaped.
pub fn encode_sorted_string(out: &mut Vec<u8>, bytes: &[u8]) {
    encode_bytes(out, bytes, "\u{fffd}");
}

fn encode_bytes(out: &mut Vec<u8>, bytes: &[u8], invalid: &'static str) {
    quote(bytes, invalid, |part| match part {
        Part::Literal(s) | Part::Escape(s) => out.extend_from_slice(s.as_bytes()),
    });
}

/// Append a valid UTF-8 string to the document, including quotes.
pub fn json_string(out: &mut String, value: &str) {
    quote(value.as_bytes(), "\\ufffd", |part| match part {
        Part::Literal(s) | Part::Escape(s) => out.push_str(s),
    });
}

/// Append a Go string, passing only unescaped characters through the
/// caller's string representation. Each invalid byte becomes `\ufffd`.
pub fn json_bytes(out: &mut String, bytes: &[u8], push: fn(&mut String, char)) {
    quote(bytes, "\\ufffd", |part| match part {
        Part::Literal(s) => {
            for c in s.chars() {
                push(out, c);
            }
        }
        Part::Escape(s) => out.push_str(s),
    });
}

/// Quote an application-decoded Go string, where each `None` represents
/// one invalid byte. Only ordinary runes use the caller's representation.
pub fn json_runes(
    out: &mut String,
    runes: impl IntoIterator<Item = Option<char>>,
    push: fn(&mut String, char),
) {
    out.push('"');
    for rune in runes {
        if let Some(c) = rune {
            if let Some(escaped) = escape_char(c) {
                out.push_str(escaped);
            } else {
                push(out, c);
            }
        } else {
            out.push_str("\\ufffd");
        }
    }
    out.push('"');
}

/// Compact a validated raw JSON message as Go's `json.Marshal` does.
/// The caller checks syntax and nesting. Inside strings the raw bytes,
/// including malformed UTF-8 and existing escapes, survive unchanged
/// except for the five HTML-sensitive characters.
#[must_use]
pub fn compact(mut source: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(source.len());
    let mut quoted = false;
    while let Some((&byte, rest)) = source.split_first() {
        source = rest;
        match byte {
            b' ' | b'\t' | b'\r' | b'\n' if !quoted => {}
            b'"' => {
                quoted = !quoted;
                out.push(byte);
            }
            b'\\' if quoted => {
                out.push(byte);
                if let Some((&escaped, rest)) = source.split_first() {
                    out.push(escaped);
                    source = rest;
                }
            }
            b'<' => out.extend_from_slice(b"\\u003c"),
            b'>' => out.extend_from_slice(b"\\u003e"),
            b'&' => out.extend_from_slice(b"\\u0026"),
            0xe2 if source.starts_with(&[0x80, 0xa8]) => {
                out.extend_from_slice(b"\\u2028");
                source = &source[2..];
            }
            0xe2 if source.starts_with(&[0x80, 0xa9]) => {
                out.extend_from_slice(b"\\u2029");
                source = &source[2..];
            }
            _ => out.push(byte),
        }
    }
    out
}
