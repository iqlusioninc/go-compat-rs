//! Go `strconv` integer and boolean parsing, including the value on error.
//!
//! Base zero infers binary, octal, hexadecimal or decimal and allows Go
//! integer separators. Explicit bases 2 through 36 accept digits without
//! prefixes or separators. Parsing and error construction borrow the input.
//!
//! A bit size of zero selects the Go amd64 default of 64 bits. Use an
//! explicit bit size or [`IntSize`] when modeling another target.
//!
//! ```
//! use go_compat_strconv::{ErrorKind, parse_int, parse_uint};
//!
//! assert_eq!(parse_int(b"-128", 10, 8), Ok(-128));
//! assert_eq!(parse_uint(b"0x_fF", 0, 8), Ok(255));
//! assert_eq!(parse_uint(b"z", 36, 8), Ok(35));
//! let failure = parse_uint(b"256tail", 10, 8).unwrap_err();
//! assert_eq!(failure.value, 255);
//! assert_eq!(failure.kind, ErrorKind::Range);
//! ```

#![no_std]

use core::{error, fmt};

/// The conversion that reported a Go `NumError`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    /// `strconv.ParseInt`
    ParseInt,
    /// `strconv.ParseUint`
    ParseUint,
    /// `strconv.Atoi`
    Atoi,
    /// `strconv.ParseBool`
    ParseBool,
}

impl fmt::Display for Operation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match *self {
            Self::ParseInt => "ParseInt",
            Self::ParseUint => "ParseUint",
            Self::Atoi => "Atoi",
            Self::ParseBool => "ParseBool",
        })
    }
}

/// Why the conversion failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorKind {
    /// Invalid spelling or missing input.
    Syntax,
    /// The result does not fit the requested bit size.
    Range,
    /// The base must be zero or in 2 through 36.
    InvalidBase(i32),
    /// The requested bit size is outside Go's supported range.
    InvalidBitSize(i32),
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Syntax => f.write_str("invalid syntax"),
            Self::Range => f.write_str("value out of range"),
            Self::InvalidBase(base) => write!(f, "invalid base {base}"),
            Self::InvalidBitSize(bits) => write!(f, "invalid bit size {bits}"),
        }
    }
}

impl error::Error for ErrorKind {}

/// A Go conversion error, with its original input bytes and returned value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NumError<'a, T> {
    /// The Go function that reported the error.
    pub operation: Operation,
    /// The input Go string's raw bytes.
    pub input: &'a [u8],
    /// Go's error classification.
    pub kind: ErrorKind,
    /// Go's return value alongside the error.
    pub value: T,
}

impl<T> fmt::Display for NumError<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "strconv.{}: parsing {}: {}",
            self.operation,
            go_compat_strings::quote_bytes(self.input),
            self.kind,
        )
    }
}

impl<T: fmt::Debug> error::Error for NumError<'_, T> {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.kind)
    }
}

/// Parses a boolean with the exact spelling rules of Go's `strconv.ParseBool`.
///
/// `1`, `t`, `T`, `true`, `True` and `TRUE` are true. The corresponding
/// false spellings are `0`, `f`, `F`, `false`, `False` and `FALSE`.
///
/// # Errors
///
/// All other inputs, including leading or trailing whitespace, return
/// [`ErrorKind::Syntax`] with `false` as the accompanying value.
///
/// ```
/// use go_compat_strconv::parse_bool;
///
/// assert_eq!(parse_bool(b"T"), Ok(true));
/// assert_eq!(parse_bool(b"0"), Ok(false));
/// assert!(parse_bool(b"tRuE").is_err());
/// ```
pub fn parse_bool(input: &[u8]) -> Result<bool, NumError<'_, bool>> {
    match input {
        b"1" | b"t" | b"T" | b"true" | b"True" | b"TRUE" => Ok(true),
        b"0" | b"f" | b"F" | b"false" | b"False" | b"FALSE" => Ok(false),
        _ => Err(NumError {
            operation: Operation::ParseBool,
            input,
            kind: ErrorKind::Syntax,
            value: false,
        }),
    }
}

/// Go `int` size for [`atoi`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IntSize {
    /// Model a Go target with 32-bit `int`.
    Bits32,
    /// Model a Go target with 64-bit `int`.
    Bits64,
}

/// Parses an integer as Go's `strconv.ParseUint(input, base, bit_size)`.
///
/// # Errors
///
/// An unsigned value must contain digits without a sign. Overflow returns
/// a saturated value and stops the scan before inspecting any later bytes.
/// Empty input is a syntax error even for an invalid bit size.
pub fn parse_uint(input: &[u8], base: i32, bit_size: i32) -> Result<u64, NumError<'_, u64>> {
    parse_magnitude(input, base, bit_size).map_err(|(value, kind)| NumError {
        operation: Operation::ParseUint,
        input,
        kind,
        value,
    })
}

/// Parses an integer as Go's `strconv.ParseInt(input, base, bit_size)`.
///
/// # Errors
///
/// Allows an optional leading sign. Go scans the unsigned magnitude at the
/// requested width before checking the signed range, so an invalid digit
/// can take precedence over signed overflow.
pub fn parse_int(input: &[u8], base: i32, bit_size: i32) -> Result<i64, NumError<'_, i64>> {
    parse_signed(input, base, bit_size, Operation::ParseInt)
}

/// Parses Go's `strconv.Atoi` for an explicit Go `int` size.
///
/// # Errors
///
/// Reports syntax or range errors as `strconv.Atoi`. A range error includes
/// the saturated signed result.
pub fn atoi(input: &[u8], size: IntSize) -> Result<i64, NumError<'_, i64>> {
    let bits = match size {
        IntSize::Bits32 => 32,
        IntSize::Bits64 => 64,
    };
    parse_signed(input, 10, bits, Operation::Atoi)
}

fn effective_size(bit_size: i32) -> i32 {
    if bit_size == 0 { 64 } else { bit_size }
}

// Only base zero recognizes a prefix. A leading zero also counts as a
// digit, so both 0_7 and 0o_7 are valid. A bare 0x falls back to octal
// with an invalid digit, while 0 alone evaluates to zero.
fn inferred(input: &[u8]) -> (u64, &[u8]) {
    match input {
        [b'0', b'b' | b'B', digits @ ..] if !digits.is_empty() => (2, digits),
        [b'0', b'o' | b'O', digits @ ..] if !digits.is_empty() => (8, digits),
        [b'0', b'x' | b'X', digits @ ..] if !digits.is_empty() => (16, digits),
        [b'0', digits @ ..] => (8, digits),
        _ => (10, input),
    }
}

fn parse_magnitude(input: &[u8], base: i32, bit_size: i32) -> Result<u64, (u64, ErrorKind)> {
    let syntax = (0, ErrorKind::Syntax);
    if input.is_empty() {
        return Err(syntax);
    }
    let (radix, digits) = match base {
        0 => inferred(input),
        2..=36 => (u64::from(base.unsigned_abs()), input),
        _ => return Err((0, ErrorKind::InvalidBase(base))),
    };
    let bits = effective_size(bit_size);
    if !(1..=64).contains(&bits) {
        return Err((0, ErrorKind::InvalidBitSize(bit_size)));
    }
    let limit = u64::MAX >> (64 - bits);
    let mut value = 0u64;
    // Go validates separator placement only after the digit loop. Remember
    // bad placement until then so an earlier return on overflow still wins.
    let mut after_digit = digits.len() != input.len();
    let mut bad_separator = false;
    for &byte in digits {
        let digit = match byte {
            b'_' if base == 0 => {
                bad_separator |= !after_digit;
                after_digit = false;
                continue;
            }
            b'0'..=b'9' => byte - b'0',
            b'a'..=b'z' => byte - b'a' + 10,
            b'A'..=b'Z' => byte - b'A' + 10,
            _ => return Err(syntax),
        };
        after_digit = true;
        let digit = u64::from(digit);
        if digit >= radix {
            return Err(syntax);
        }
        let Some(next) = value.checked_mul(radix).and_then(|n| n.checked_add(digit)) else {
            return Err((limit, ErrorKind::Range));
        };
        if next > limit {
            return Err((limit, ErrorKind::Range));
        }
        value = next;
    }
    if bad_separator || !after_digit {
        return Err(syntax);
    }
    Ok(value)
}

fn parse_signed(
    input: &[u8],
    base: i32,
    bit_size: i32,
    operation: Operation,
) -> Result<i64, NumError<'_, i64>> {
    let (negative, digits) = match input {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, input),
    };
    let fail = |value, kind| NumError {
        operation,
        input,
        kind,
        value,
    };
    let magnitude = match parse_magnitude(digits, base, bit_size) {
        Ok(value) | Err((value, ErrorKind::Range)) => value,
        Err((_, kind)) => return Err(fail(0, kind)),
    };
    // As in Go, check the saturated unsigned magnitude against the signed
    // range. For a one-bit negative integer the unsigned limit and the
    // negative cutoff are both one, so Go accepts the saturated result.
    let cutoff = 1u64 << (effective_size(bit_size) - 1);
    let limit = cutoff - u64::from(!negative);
    let apply_sign = |magnitude: u64| {
        let value = magnitude.cast_signed();
        if negative {
            value.wrapping_neg()
        } else {
            value
        }
    };
    if magnitude > limit {
        return Err(fail(apply_sign(limit), ErrorKind::Range));
    }
    Ok(apply_sign(magnitude))
}
