//! Go encoding/json decoding into []byte. Strings select the standard
//! padded alphabet and may contain nonzero unused bits.

use super::{Kind, Value};
use alloc::{format, string::String, vec::Vec};

fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

fn unpack([a, b, c, d]: [u8; 4]) -> [u8; 3] {
    [a << 2 | b >> 4, b << 4 | c >> 2, c << 6 | d]
}

/// Decode Go's padded standard base64. Ignore CR and LF, including
/// between padding characters, but count them in error positions.
///
/// # Errors
/// Returns the offset reported by Go's `base64.CorruptInputError`.
pub fn decode_base64_std(raw: &[u8]) -> Result<Vec<u8>, usize> {
    let mut input = raw
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, b)| !matches!(b, b'\n' | b'\r'));
    let mut output = Vec::with_capacity(raw.len() / 4 * 3);
    let mut group = [0u8; 4];
    let mut used = 0;
    while let Some((offset, byte)) = input.next() {
        if byte == b'=' {
            if used < 2 {
                return Err(offset);
            }
            if used == 2 {
                let (second, pad) = input.next().ok_or(raw.len())?;
                if pad != b'=' {
                    return Err(second - 1);
                }
            }
            if let Some((extra, _)) = input.next() {
                return Err(extra);
            }
            output.extend_from_slice(&unpack(group)[..used - 1]);
            return Ok(output);
        }
        group[used] = digit(byte).ok_or(offset)?;
        used += 1;
        if used == 4 {
            output.extend_from_slice(&unpack(group));
            used = 0;
        }
    }
    if used != 0 {
        return Err(raw.len() - used);
    }
    Ok(output)
}

/// Decode a JSON value as Go's byte slice, retaining nil versus empty.
///
/// # Errors
/// Returns the Go type, range or base64 error for invalid input.
pub fn bytes_value(value: &Value) -> Result<Option<Vec<u8>>, String> {
    match &value.kind {
        Kind::Null => Ok(None),
        Kind::String(text) => decode_base64_std(text.as_bytes())
            .map(Some)
            .map_err(|offset| format!("illegal base64 data at input byte {offset}")),
        Kind::Array(items) => items
            .iter()
            .map(|item| match &item.kind {
                Kind::Null => Ok(0),
                Kind::Number(n) => n.parse::<u8>().map_err(|_| {
                    format!("json: cannot unmarshal number {n} into Go value of type uint8")
                }),
                other => Err(other.unmarshal_error("uint8")),
            })
            .collect::<Result<Vec<_>, _>>()
            .map(Some),
        other => Err(other.unmarshal_error("[]uint8")),
    }
}
