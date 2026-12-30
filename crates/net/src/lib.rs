//! Go `net.SplitHostPort` over borrowed inputs, without network access.
//!
//! This is a delimiter parser. Callers can apply their own host rules and
//! numeric port bounds after splitting.
//!
//! ```
//! use go_compat_net::split_host_port;
//!
//! assert_eq!(split_host_port("[::1%lo0]:http"), Ok(("::1%lo0", "http")));
//! assert_eq!(split_host_port("example.org:"), Ok(("example.org", "")));
//! ```

#![no_std]

use core::{fmt, ops::Range};

/// Why Go could not split a host and port.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddrErrorKind {
    /// The last colon is missing or is not the bracketed host's separator.
    MissingPort,
    /// An opening bracket is present without a matching closing bracket.
    MissingBracket,
    /// The unbracketed host or text after a bracketed host has extra colons.
    TooManyColons,
    /// An opening bracket appears outside its permitted leading position.
    UnexpectedOpenBracket,
    /// A closing bracket appears outside its permitted position.
    UnexpectedCloseBracket,
}

impl AddrErrorKind {
    /// Go's `net.AddrError.Err` without the address prefix.
    #[must_use]
    pub const fn message(self) -> &'static str {
        match self {
            Self::MissingPort => "missing port in address",
            Self::MissingBracket => "missing ']' in address",
            Self::TooManyColons => "too many colons in address",
            Self::UnexpectedOpenBracket => "unexpected '[' in address",
            Self::UnexpectedCloseBracket => "unexpected ']' in address",
        }
    }
}

impl fmt::Display for AddrErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message())
    }
}

/// Go's `net.AddrError` for a failed split, borrowing the original bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AddrError<'a> {
    /// Original address bytes.
    pub address: &'a [u8],
    /// Why the split failed.
    pub kind: AddrErrorKind,
}

impl AddrError<'_> {
    /// Iterates the exact Go error message bytes without allocating.
    pub fn message_bytes(&self) -> impl Iterator<Item = u8> + '_ {
        let (prefix, separator): (&[u8], &[u8]) = if self.address.is_empty() {
            (b"", b"")
        } else {
            (b"address ", b": ")
        };
        prefix
            .iter()
            .chain(self.address)
            .chain(separator)
            .chain(self.kind.message().as_bytes())
            .copied()
    }
}

impl fmt::Display for AddrError<'_> {
    /// Formats the Go diagnostic, replacing ill-formed UTF-8 for display.
    /// Use [`Self::message_bytes`] for a lossless representation.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if !self.address.is_empty() {
            f.write_str("address ")?;
            for chunk in self.address.utf8_chunks() {
                f.write_str(chunk.valid())?;
                if !chunk.invalid().is_empty() {
                    f.write_str("\u{fffd}")?;
                }
            }
            f.write_str(": ")?;
        }
        f.write_str(self.kind.message())
    }
}

impl core::error::Error for AddrError<'_> {}

/// Splits a UTF-8 address into a borrowed host and port.
///
/// # Errors
///
/// Reports Go's delimiter and bracket errors. Empty host or port parts
/// are allowed when the delimiters otherwise match.
pub fn split_host_port(address: &str) -> Result<(&str, &str), AddrError<'_>> {
    let (host, port) = split(address.as_bytes())?;
    // All boundaries are ASCII delimiter positions or ends of the input.
    Ok((&address[host], &address[port]))
}

/// Splits arbitrary Go string bytes into a borrowed host and port.
///
/// # Errors
///
/// Reports the same delimiter and bracket errors as [`split_host_port`].
pub fn split_host_port_bytes(address: &[u8]) -> Result<(&[u8], &[u8]), AddrError<'_>> {
    let (host, port) = split(address)?;
    Ok((&address[host], &address[port]))
}

fn split(address: &[u8]) -> Result<(Range<usize>, Range<usize>), AddrError<'_>> {
    let fail = |kind| AddrError { address, kind };
    let colon = address
        .iter()
        .rposition(|&byte| byte == b':')
        .ok_or_else(|| fail(AddrErrorKind::MissingPort))?;
    let (host, open_start, close_start) = if address.starts_with(b"[") {
        let close = address
            .iter()
            .position(|&byte| byte == b']')
            .ok_or_else(|| fail(AddrErrorKind::MissingBracket))?;
        let after = close + 1;
        if after != colon {
            let kind = if address.get(after) == Some(&b':') {
                AddrErrorKind::TooManyColons
            } else {
                AddrErrorKind::MissingPort
            };
            return Err(fail(kind));
        }
        (1..close, 1, after)
    } else {
        if address[..colon].contains(&b':') {
            return Err(fail(AddrErrorKind::TooManyColons));
        }
        (0..colon, 0, 0)
    };

    if address[open_start..].contains(&b'[') {
        return Err(fail(AddrErrorKind::UnexpectedOpenBracket));
    }
    if address[close_start..].contains(&b']') {
        return Err(fail(AddrErrorKind::UnexpectedCloseBracket));
    }
    Ok((host, colon + 1..address.len()))
}
