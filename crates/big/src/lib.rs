//! Parses byte strings with the base-zero and base-ten behavior of Go
//! `math/big.Int.SetString`. Both modes require the entire input to match.
//!
//! ```rust
//! use go_compat_big::{Base, ScanError, parse_bounded};
//!
//! assert_eq!(parse_bounded(b"0x_1f", Base::Auto, 2), Ok(31.into()));
//! assert_eq!(parse_bounded(b"0x_1f", Base::Ten, 2), Err(ScanError::Syntax));
//! assert_eq!(parse_bounded(b"000123", Base::Ten, 2), Err(ScanError::TooLong));
//! ```

#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use num_bigint::{BigInt, Sign};

/// Which `SetString` base to emulate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base {
    /// `base == 0`: Go literal syntax (prefixes and `_` separators).
    Auto,
    /// `base == 10`: plain decimal digits.
    Ten,
}

/// Parses `s` exactly like Go's `new(big.Int).SetString(s, base)`, returning
/// `None` where Go returns `ok == false`. This API is for legacy fields
/// that require arbitrary precision. Use [`parse_bounded`] to limit
/// conversion workspace.
#[must_use]
pub fn parse_go_big_int(s: &[u8], base: Base) -> Option<BigInt> {
    scan(s, base, usize::MAX)?.ok()
}

/// Error classification without allocating a copy of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanError {
    /// The entire input must match the selected grammar.
    Syntax,
    /// The value exceeds the requested count of significant digits.
    TooLong,
}

/// Parses a Go integer using a configurable significant digit limit.
///
/// The bound counts digits in the selected radix, starting at the first
/// nonzero digit. Signs, prefixes, separators, and leading zeros do not
/// count. Zero has no significant digits and is accepted at any limit.
///
/// # Errors
///
/// Returns [`ScanError::Syntax`] for invalid input and [`ScanError::TooLong`]
/// for valid input beyond the limit. Syntax errors take precedence.
pub fn parse_bounded(s: &[u8], base: Base, limit: usize) -> Result<BigInt, ScanError> {
    scan(s, base, limit).ok_or(ScanError::Syntax)?
}

// Syntax errors take precedence over overflow, including a trailing separator.
fn scan(s: &[u8], base: Base, limit: usize) -> Option<Result<BigInt, ScanError>> {
    let auto = base == Base::Auto;

    // scanSign
    let (neg, mut pos) = match s.first() {
        None => return None,
        Some(b'-') => (true, 1),
        Some(b'+') => (false, 1),
        Some(_) => (false, 0),
    };

    // nat.scan
    let mut prev = b'.';
    let mut inval_sep = false;
    let mut count = 0usize;
    let mut radix: u8 = 10;
    let mut prefix = 0u8;
    let mut ch = s.get(pos).copied();

    if auto && ch == Some(b'0') {
        prev = b'0';
        count = 1;
        pos += 1;
        ch = s.get(pos).copied();
        if let Some(c) = ch {
            (radix, prefix) = match c {
                b'b' | b'B' => (2, b'b'),
                b'o' | b'O' => (8, b'o'),
                b'x' | b'X' => (16, b'x'),
                _ => (8, b'0'),
            };
            count = 0; // prefix is not counted
            if prefix != b'0' {
                pos += 1;
                ch = s.get(pos).copied();
            }
        }
    }

    let mut digits: Vec<u8> = Vec::with_capacity(s.len().min(limit));
    let mut too_long = false;
    while let Some(c) = ch {
        if c == b'_' && auto {
            if prev != b'0' {
                inval_sep = true;
            }
            prev = b'_';
        } else {
            let d = match c {
                b'0'..=b'9' => c - b'0',
                b'a'..=b'z' => c - b'a' + 10,
                b'A'..=b'Z' => c - b'A' + 10,
                _ => u8::MAX,
            };
            if d >= radix {
                // The byte does not belong to the number; Go then fails
                // because the input was not fully consumed.
                return None;
            }
            prev = b'0';
            count += 1;
            if d != 0 || !digits.is_empty() {
                if digits.len() == limit {
                    too_long = true;
                } else {
                    digits.push(d);
                }
            }
        }
        pos += 1;
        ch = s.get(pos).copied();
    }

    if inval_sep || prev == b'_' {
        return None;
    }
    if count == 0 {
        // Only the octal prefix `0` (interpreted as decimal 0) is valid.
        return (prefix == b'0').then(|| Ok(BigInt::default()));
    }
    if too_long {
        return Some(Err(ScanError::TooLong));
    }
    if digits.is_empty() {
        return Some(Ok(BigInt::default()));
    }
    let sign = if neg { Sign::Minus } else { Sign::Plus };
    BigInt::from_radix_be(sign, &digits, u32::from(radix)).map(Ok)
}
