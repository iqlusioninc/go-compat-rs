//! UTC timestamps for Go's time package.

use alloc::string::String;
use core::fmt::Write as _;

/// Layout for a UTC timestamp with a fixed nine-digit fraction and no zone.
pub const FIXED_NANOS_LAYOUT: &str = "2006-01-02T15:04:05.000000000";
/// Length of [`format_fixed_nanos`] output for years 0..=9999.
pub const FIXED_NANOS_LEN: usize = 29;

const NANOS_PER_SEC: i128 = 1_000_000_000;

/// Unix seconds of Go's zero `time.Time`.
pub const GO_ZERO_UNIX_SECONDS: i64 = -62_135_596_800;

/// Nanoseconds since the Unix epoch. Keep the full signed range of
/// Unix seconds and allow non-normalized fractional fields.
#[must_use]
pub fn unix_nanos(seconds: i64, nanos: i32) -> i128 {
    i128::from(seconds) * NANOS_PER_SEC + i128::from(nanos)
}

/// Inverse of [`unix_nanos`] after adding a signed duration. The fraction
/// always lies in `0..1_000_000_000`, even before the epoch. Return wide
/// seconds so the caller can check the range of its own wire type.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "the positive remainder is less than one billion"
)]
pub const fn split_unix_nanos(total: i128) -> (i128, i32) {
    (
        total.div_euclid(NANOS_PER_SEC),
        total.rem_euclid(NANOS_PER_SEC) as i32,
    )
}

// Howard Hinnant's civil-date algorithms.
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = i64::from(m);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "Hinnant's civil_from_days: month and day are small and never negative"
)]
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Break down `time.Unix(seconds, nanos).UTC()` as
/// (year, month, day, hour, minute, second, nanosecond).
///
/// Go 1.26 computes calendar fields relative to March 1 of year
/// −292277022400. Seconds just before that epoch wrap to positive years
/// when Go converts the offset to unsigned absolute seconds.
#[must_use]
#[expect(
    clippy::cast_possible_truncation,
    reason = "Unix seconds wrap after normalization, absolute days fit i64 and seconds of day fit u32"
)]
pub fn to_civil(seconds: i64, nanos: i32) -> (i64, u32, u32, u32, u32, u32, u32) {
    const DAYS_TO_UNIX: i64 = (292_277_022_400 / 400) * 146_097 + 719_468;
    const SECONDS_TO_UNIX: i64 = DAYS_TO_UNIX * 86_400;
    let (secs, nanos) = split_unix_nanos(unix_nanos(seconds, nanos));
    let absolute = (secs as i64).wrapping_add(SECONDS_TO_UNIX).cast_unsigned();
    let (year, month, day) = civil_from_days((absolute / 86_400).cast_signed() - DAYS_TO_UNIX);
    let clock = (absolute % 86_400) as u32;
    (
        year,
        month,
        day,
        clock / 3600,
        clock % 3600 / 60,
        clock % 60,
        nanos.cast_unsigned(),
    )
}

#[derive(Clone, Copy)]
enum Layout {
    Rfc3339,
    Rfc3339Nano,
    FixedNanos,
    Display,
}

fn format_utc(seconds: i64, nanos: i32, layout: Layout) -> String {
    let (year, month, day, hour, minute, second, fraction) = to_civil(seconds, nanos);
    let mut out = String::with_capacity(40);
    if year < 0 {
        out.push('-');
    }
    let sep = if matches!(layout, Layout::Display) {
        ' '
    } else {
        'T'
    };
    let _ = write!(
        out,
        "{:04}-{month:02}-{day:02}{sep}{hour:02}:{minute:02}:{second:02}",
        year.unsigned_abs()
    );
    if matches!(layout, Layout::FixedNanos) {
        let _ = write!(out, ".{fraction:09}");
        return out;
    }
    if fraction != 0 && !matches!(layout, Layout::Rfc3339) {
        let _ = write!(out, ".{fraction:09}");
        out.truncate(out.trim_end_matches('0').len());
    }
    if matches!(layout, Layout::Display) {
        out.push_str(" +0000 UTC");
    } else {
        out.push('Z');
    }
    out
}

/// Go `t.UTC().Format(time.RFC3339)`. Discards the normalized fraction.
#[must_use]
pub fn format_rfc3339(seconds: i64, nanos: i32) -> String {
    format_utc(seconds, nanos, Layout::Rfc3339)
}

/// Go `t.UTC().Format(time.RFC3339Nano)`. Trims trailing fractional zeros.
#[must_use]
pub fn format_rfc3339_nano(seconds: i64, nanos: i32) -> String {
    format_utc(seconds, nanos, Layout::Rfc3339Nano)
}

/// Go `t.UTC().Format("2006-01-02T15:04:05.000000000")` with nine digits
/// after the decimal point and no time zone suffix.
#[must_use]
pub fn format_fixed_nanos(seconds: i64, nanos: i32) -> String {
    format_utc(seconds, nanos, Layout::FixedNanos)
}

/// Go `t.UTC().String()` with a space between the date and time,
/// a trimmed fraction, and the `+0000 UTC` suffix.
#[must_use]
pub fn go_time_string(seconds: i64, nanos: i32) -> String {
    format_utc(seconds, nanos, Layout::Display)
}

fn digits(b: &[u8]) -> Option<u32> {
    if b.is_empty() || !b.iter().all(u8::is_ascii_digit) {
        return None;
    }
    b.iter().try_fold(0u32, |acc, c| {
        acc.checked_mul(10)?.checked_add(u32::from(c - b'0'))
    })
}

fn days_in_month(y: i64, m: u32) -> u32 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

// Consume the common date and clock. Go's layout parser accepts a one-digit
// hour even though the fast RFC 3339 path requires both digits.
fn date_clock(input: &[u8]) -> Option<(i64, &[u8])> {
    let date = input.get(..11)?;
    if date[4] != b'-' || date[7] != b'-' || date[10] != b'T' {
        return None;
    }
    let year = i64::from(digits(&date[..4])?);
    let month = digits(&date[5..7])?;
    let day = digits(&date[8..10])?;
    if !(1..=12).contains(&month) || !(1..=days_in_month(year, month)).contains(&day) {
        return None;
    }
    let hour_end = if input.get(12) == Some(&b':') { 12 } else { 13 };
    let hour = digits(input.get(11..hour_end)?)?;
    let tail = input.get(hour_end..hour_end + 6)?;
    if tail[0] != b':' || tail[3] != b':' {
        return None;
    }
    let minute = digits(&tail[1..3])?;
    let second = digits(&tail[4..6])?;
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let secs =
        days_from_civil(year, month, day) * 86_400 + i64::from(hour * 3600 + minute * 60 + second);
    Some((secs, &input[hour_end + 6..]))
}

/// Parse the layout [`FIXED_NANOS_LAYOUT`] as UTC. Like Go's `time.Parse`,
/// this requires a four-digit year and a nine-byte fraction following a
/// period or comma. A leading sign occupies one byte of the fraction.
/// Negative values are invalid, but negative zero is accepted.
#[must_use]
pub fn parse_fixed_nanos(input: &[u8]) -> Option<(i64, i32)> {
    let (secs, tail) = date_clock(input)?;
    if tail.len() != 10 || !matches!(tail[0], b'.' | b',') {
        return None;
    }
    // The fixed layout passes all nine bytes to time.atoi, which accepts
    // a sign. RFC3339Nano instead scans only digits before conversion.
    let nanos = match &tail[1..] {
        [b'+', rest @ ..] => digits(rest)?,
        b"-00000000" => 0,
        fraction => digits(fraction)?,
    };
    Some((secs, i32::try_from(nanos).ok()?))
}

/// Parse a Go `time.RFC3339Nano` timestamp into Unix seconds and a
/// nonnegative nanosecond fraction. Returns `None` on a parse error.
///
/// Go's `time.Parse` falls back to its layout parser, which accepts a
/// one-digit hour, a comma for the decimal point and offsets up to
/// `±24:60`. Digits beyond nanosecond precision are consumed and discarded.
/// The input zone affects the result but is not retained.
#[must_use]
pub fn parse_rfc3339_nano(input: &[u8]) -> Option<(i64, i32)> {
    let (secs, tail) = date_clock(input)?;
    let (nanos, zone) = if let [b'.' | b',', rest @ ..] = tail {
        let len = rest.iter().take_while(|ch| ch.is_ascii_digit()).count();
        let width = len.min(9);
        let mut value = digits(&rest[..width])?;
        for _ in width..9 {
            value *= 10;
        }
        (i32::try_from(value).ok()?, &rest[len..])
    } else {
        (0, tail)
    };
    if zone == b"Z" {
        return Some((secs, nanos));
    }
    if zone.len() != 6 || zone[3] != b':' {
        return None;
    }
    let hours = digits(&zone[1..3])?;
    let minutes = digits(&zone[4..])?;
    if hours > 24 || minutes > 60 {
        return None;
    }
    let offset = i64::from(hours * 3600 + minutes * 60);
    match zone[0] {
        b'+' => Some((secs - offset, nanos)),
        b'-' => Some((secs + offset, nanos)),
        _ => None,
    }
}
