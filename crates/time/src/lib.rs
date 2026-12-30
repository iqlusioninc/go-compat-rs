//! Go-compatible signed durations and UTC timestamps.
//!
//! Adapted from the Go Authors' Go 1.26.10 standard library `src/time/format.go`
//! and `src/time/time.go`. See the adjacent `NOTICE` for attribution and license.
//!
//! ```
//! use go_compat_time::{go_duration_string, parse_duration, parse_duration_bytes};
//!
//! assert_eq!(parse_duration("1m0.25s"), Ok(60_250_000_000));
//! assert_eq!(go_duration_string(1_500), "1.5µs");
//! assert_eq!(parse_duration_bytes(b"1us"), Ok(1_000));
//! ```
//!
//! ```
//! use go_compat_time::{parse_rfc3339_nano, format_rfc3339_nano};
//!
//! let when = parse_rfc3339_nano(b"1970-01-01T1:00:00,125+01:00");
//! assert_eq!(when, Some((0, 125_000_000)));
//! assert_eq!(format_rfc3339_nano(0, -1), "1969-12-31T23:59:59.999999999Z");
//! ```
#![no_std]

extern crate alloc;

mod utc;
pub use utc::{
    FIXED_NANOS_LAYOUT, FIXED_NANOS_LEN, GO_ZERO_UNIX_SECONDS, format_fixed_nanos, format_rfc3339,
    format_rfc3339_nano, go_time_string, parse_fixed_nanos, parse_rfc3339_nano, split_unix_nanos,
    to_civil, unix_nanos,
};

use alloc::{borrow::ToOwned, format, string::String, vec::Vec};
use core::fmt::Write as _;

/// Go `time.Duration(n).String()` with the input clamped to the signed
/// 64-bit range.
#[must_use]
pub fn go_duration_string(n: i128) -> String {
    let dur = i64::try_from(n).unwrap_or(if n < 0 { i64::MIN } else { i64::MAX });
    let mut rem = dur.unsigned_abs();
    let mut out = String::new();
    if rem < 1_000_000_000 {
        if rem == 0 {
            return "0s".to_owned();
        }
        let (prec, unit) = if rem < 1_000 {
            (0, "ns")
        } else if rem < 1_000_000 {
            (3, "\u{b5}s")
        } else {
            (6, "ms")
        };
        let (frac, rest) = fmt_frac(rem, prec);
        let _ = write!(out, "{rest}{frac}{unit}");
    } else {
        let (frac, secs) = fmt_frac(rem, 9);
        rem = secs;
        let sec = format!("{}{frac}s", rem % 60);
        rem /= 60;
        if rem > 0 {
            let m = format!("{}m", rem % 60);
            rem /= 60;
            if rem > 0 {
                let _ = write!(out, "{rem}h");
            }
            out.push_str(&m);
        }
        out.push_str(&sec);
    }
    if dur < 0 {
        out.insert(0, '-');
    }
    out
}

/// Go `fmtFrac`: the fractional digits of `v / 10^prec` without trailing
/// zeros (with a leading '.' when non-empty) and the integer part.
fn fmt_frac(mut v: u64, prec: u32) -> (String, u64) {
    let mut digits = Vec::new();
    let mut print = false;
    for _ in 0..prec {
        let digit = v % 10;
        print = print || digit != 0;
        if print {
            digits.push(char::from(b'0' + u8::try_from(digit).unwrap_or(0)));
        }
        v /= 10;
    }
    let mut s = String::new();
    if print {
        s.push('.');
        s.extend(digits.iter().rev());
    }
    (s, v)
}

/// Quote the bytes of a value or layout in a Go `time.ParseError`.
///
/// Go's time package escapes each byte below 0x20 or above 0x7f as
/// `\xNN`, even for valid multi-byte characters. It preserves DEL and
/// escapes a backslash or double quote with a backslash. This is
/// also the quoting convention used by `time.ParseDuration`.
///
/// ```
/// use go_compat_time::quote_parse_input;
/// assert_eq!(quote_parse_input("é".as_bytes()), r#""\xc3\xa9""#);
/// ```
#[must_use]
pub fn quote_parse_input(s: &[u8]) -> String {
    let mut out = String::from("\"");
    for &b in s {
        if (b' '..0x80).contains(&b) {
            if b == b'\"' || b == b'\\' {
                out.push('\\');
            }
            out.push(char::from(b));
        } else {
            let _ = core::fmt::Write::write_fmt(&mut out, format_args!("\\x{b:02x}"));
        }
    }
    out.push('\"');
    out
}

/// Go's `time.ParseDuration` in nanoseconds.
///
/// # Errors
///
/// Returns the Go parser's message for malformed input, unsupported units
/// or values outside the signed 64-bit range.
pub fn parse_duration(orig: &str) -> Result<i64, String> {
    parse_duration_bytes(orig.as_bytes())
}

/// Go's `time.ParseDuration` over the bytes of a Go string, in nanoseconds.
///
/// Unlike [`parse_duration`], this accepts invalid UTF-8 bytes and preserves
/// Go's byte-wise `time.quote` diagnostics.
///
/// # Errors
///
/// Returns the Go parser's message for malformed input, unsupported units
/// or values outside the signed 64-bit range.
#[expect(
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "mirrors Go's time.ParseDuration step by step, with its short names"
)]
pub fn parse_duration_bytes(orig: &[u8]) -> Result<i64, String> {
    const LIMIT: u64 = 1 << 63;
    let invalid = || format!("time: invalid duration {}", quote_parse_input(orig));
    let mut s = orig;
    let mut neg = false;
    if let Some(&c) = s.first()
        && (c == b'-' || c == b'+')
    {
        neg = c == b'-';
        s = &s[1..];
    }
    if s == b"0" {
        return Ok(0);
    }
    if s.is_empty() {
        return Err(invalid());
    }
    let mut d: u64 = 0;
    while !s.is_empty() {
        let b0 = s[0];
        if !(b0 == b'.' || b0.is_ascii_digit()) {
            return Err(invalid());
        }
        // leadingInt
        let pl = s.len();
        let mut v: u64 = 0;
        let mut i = 0;
        while i < s.len() && s[i].is_ascii_digit() {
            if v > LIMIT / 10 {
                return Err(invalid());
            }
            v = v * 10 + u64::from(s[i] - b'0');
            if v > LIMIT {
                return Err(invalid());
            }
            i += 1;
        }
        s = &s[i..];
        let pre = pl != s.len();
        let mut post = false;
        let mut f: u64 = 0;
        let mut scale = 1f64;
        if s.first() == Some(&b'.') {
            s = &s[1..];
            let pl = s.len();
            let mut i = 0;
            let mut overflow = false;
            while i < s.len() && s[i].is_ascii_digit() {
                if !overflow {
                    if f > (LIMIT - 1) / 10 {
                        overflow = true;
                    } else {
                        let y = f * 10 + u64::from(s[i] - b'0');
                        if y > LIMIT {
                            overflow = true;
                        } else {
                            f = y;
                            scale *= 10.0;
                        }
                    }
                }
                i += 1;
            }
            s = &s[i..];
            post = pl != s.len();
        }
        if !pre && !post {
            return Err(invalid());
        }
        let i = s
            .iter()
            .position(|&c| c == b'.' || c.is_ascii_digit())
            .unwrap_or(s.len());
        if i == 0 {
            return Err(format!(
                "time: missing unit in duration {}",
                quote_parse_input(orig)
            ));
        }
        let u = &s[..i];
        s = &s[i..];
        let unit: u64 = match u {
            b"ns" => 1,
            b"us" | b"\xc2\xb5s" | b"\xce\xbcs" => 1_000,
            b"ms" => 1_000_000,
            b"s" => 1_000_000_000,
            b"m" => 60_000_000_000,
            b"h" => 3_600_000_000_000,
            _ => {
                return Err(format!(
                    "time: unknown unit {} in duration {}",
                    quote_parse_input(u),
                    quote_parse_input(orig)
                ));
            }
        };
        if v > LIMIT / unit {
            return Err(invalid());
        }
        v *= unit;
        if f > 0 {
            #[expect(
                clippy::cast_precision_loss,
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "the range check follows the same float64 calculation as Go"
            )]
            let add = (f as f64 * (unit as f64 / scale)) as u64;
            v = v.wrapping_add(add);
            if v > LIMIT {
                return Err(invalid());
            }
        }
        d = d.wrapping_add(v);
        if d > LIMIT {
            return Err(invalid());
        }
    }
    if neg {
        #[expect(
            clippy::cast_possible_wrap,
            reason = "wrapping negation preserves the i64::MIN boundary as in Go"
        )]
        return Ok((d as i64).wrapping_neg());
    }
    if d > LIMIT - 1 {
        return Err(invalid());
    }
    #[expect(
        clippy::cast_possible_wrap,
        reason = "d is below 1 << 63 after the check above"
    )]
    Ok(d as i64)
}
