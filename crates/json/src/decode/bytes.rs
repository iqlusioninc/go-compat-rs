//! Go encoding/json decoding into []byte. Strings select the standard
//! padded alphabet and may contain nonzero unused bits.

use super::{Kind, Value};
use alloc::{format, string::String, vec::Vec};

/// Decode Go's padded standard base64. Ignore CR and LF, including
/// between padding characters, but count them in error positions.
///
/// # Errors
/// Returns the offset reported by Go's `base64.CorruptInputError`.
pub fn decode_base64_std(raw: &[u8]) -> Result<Vec<u8>, usize> {
    go_compat_base64::STD.decode(raw).map_err(|err| err.error.0)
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
