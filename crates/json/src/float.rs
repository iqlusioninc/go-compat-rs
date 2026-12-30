//! Go JSON representation of a number decoded into an interface.

use alloc::format;
use alloc::string::String;

/// Marshal a Go `float64` with `encoding/json` notation. This is for
/// values decoded through a generic JSON object. Integer fields decoded
/// into concrete types and raw JSON fragments retain their own encodings.
///
/// Return `None` for NaN and infinities, which Go refuses to marshal.
#[must_use]
pub fn float64(value: f64) -> Option<String> {
    if !value.is_finite() {
        return None;
    }
    // Use shortest round-tripping digits with ties to even. Keep the
    // sign of zero and remove the type marker on whole numbers.
    let mut buffer = zmij::Buffer::new();
    let text = buffer.format_finite(value);
    let Some((base, power)) = text.split_once('e') else {
        return Some(text.strip_suffix(".0").unwrap_or(text).into());
    };
    let exponent = power.parse::<i32>().ok()?;
    if !(-6..21).contains(&exponent) {
        return Some(format!("{base}e{exponent:+}"));
    }

    // Go uses fixed-point notation from 1e-6 up to, but excluding, 1e21.
    // Move the point without another floating-point rounding operation.
    let mut out = String::with_capacity(25);
    let digits = if let Some(positive) = base.strip_prefix('-') {
        out.push('-');
        positive
    } else {
        base
    };
    let mut digits = digits.chars().filter(char::is_ascii_digit);
    if exponent < 0 {
        out.push_str("0.");
        for _ in exponent..-1 {
            out.push('0');
        }
        out.extend(digits);
    } else {
        for _ in 0..=exponent {
            out.push(digits.next().unwrap_or('0'));
        }
        if let Some(next) = digits.next() {
            out.push('.');
            out.push(next);
            out.extend(digits);
        }
    }
    Some(out)
}
