//! Go `net/url` path and query component escaping over raw bytes.
//!
//! ```
//! use go_compat_url::{path_escape, path_unescape, query_escape, query_unescape};
//!
//! assert_eq!(path_escape(b"a b+c/"), "a%20b+c%2F");
//! assert_eq!(query_escape(b"a b+c/"), "a+b%2Bc%2F");
//! assert_eq!(path_unescape(b"a+b%FF")?.as_ref(), b"a+b\xff");
//! assert_eq!(query_unescape(b"a+b%FF")?.as_ref(), b"a b\xff");
//! # Ok::<_, go_compat_url::EscapeError<'_>>(())
//! ```

#![no_std]

extern crate alloc;

use alloc::{borrow::Cow, string::String, vec::Vec};
use core::fmt;

/// The bytes Go reports as a malformed percent escape.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EscapeError<'a> {
    /// The first malformed escape, from the percent sign through at most
    /// two following bytes.
    pub bytes: &'a [u8],
}

impl fmt::Display for EscapeError<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid URL escape {}",
            go_compat_strings::quote_bytes(self.bytes)
        )
    }
}

impl core::error::Error for EscapeError<'_> {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Path,
    Query,
}

/// Escapes a single path segment using Go's `url.PathEscape`.
/// An unchanged ASCII segment borrows its input.
#[must_use]
pub fn path_escape(input: &[u8]) -> Cow<'_, str> {
    escape(input, Mode::Path)
}

/// Escapes a query component using Go's `url.QueryEscape`.
/// ASCII space becomes `+` and an unchanged component borrows its input.
#[must_use]
pub fn query_escape(input: &[u8]) -> Cow<'_, str> {
    escape(input, Mode::Query)
}

/// Decodes percent escapes in a path using Go's `url.PathUnescape`.
/// Literal `+` bytes are preserved. Unchanged input is borrowed.
///
/// # Errors
///
/// Returns the first malformed percent escape.
pub fn path_unescape(input: &[u8]) -> Result<Cow<'_, [u8]>, EscapeError<'_>> {
    unescape(input, Mode::Path)
}

/// Decodes percent escapes in a query using Go's `url.QueryUnescape`.
/// Literal `+` bytes become spaces. Unchanged input is borrowed.
///
/// # Errors
///
/// Returns the first malformed percent escape.
pub fn query_unescape(input: &[u8]) -> Result<Cow<'_, [u8]>, EscapeError<'_>> {
    unescape(input, Mode::Query)
}

fn allowed(byte: u8, mode: Mode) -> bool {
    byte.is_ascii_alphanumeric()
        || matches!(byte, b'-' | b'_' | b'.' | b'~')
        || (mode == Mode::Path && matches!(byte, b'$' | b'&' | b'+' | b'=' | b':' | b'@'))
}

fn escape(input: &[u8], mode: Mode) -> Cow<'_, str> {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    if let Ok(text) = core::str::from_utf8(input)
        && input.iter().all(|&byte| allowed(byte, mode))
    {
        return Cow::Borrowed(text);
    }

    let mut output = String::with_capacity(input.len());
    for &byte in input {
        if allowed(byte, mode) {
            output.push(char::from(byte));
        } else if byte == b' ' && mode == Mode::Query {
            output.push('+');
        } else {
            output.push('%');
            output.push(char::from(HEX[usize::from(byte >> 4)]));
            output.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
    }
    Cow::Owned(output)
}

fn unescape(input: &[u8], mode: Mode) -> Result<Cow<'_, [u8]>, EscapeError<'_>> {
    let (len, changed) = decode(input, mode, |_| {})?;
    if !changed {
        return Ok(Cow::Borrowed(input));
    }

    let mut output = Vec::with_capacity(len);
    decode(input, mode, |byte| output.push(byte))?;
    Ok(Cow::Owned(output))
}

fn decode(
    mut input: &[u8],
    mode: Mode,
    mut put: impl FnMut(u8),
) -> Result<(usize, bool), EscapeError<'_>> {
    let mut len = 0;
    let mut changed = false;
    while let Some((&byte, rest)) = input.split_first() {
        match (byte, rest) {
            (b'%', [high, low, tail @ ..]) => {
                let (Some(high), Some(low)) = (digit(*high), digit(*low)) else {
                    return Err(EscapeError { bytes: &input[..3] });
                };
                put((high << 4) | low);
                input = tail;
                changed = true;
            }
            (b'%', _) => return Err(EscapeError { bytes: input }),
            (b'+', _) if mode == Mode::Query => {
                put(b' ');
                input = rest;
                changed = true;
            }
            _ => {
                put(byte);
                input = rest;
            }
        }
        len += 1;
    }
    Ok((len, changed))
}

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}
