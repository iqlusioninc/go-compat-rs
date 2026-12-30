//! Go `encoding/binary` 64-bit varints for byte slices and byte readers.
//!
//! Decoding accepts non-minimal encodings and ignores the suffix after a
//! completed varint. Encoding produces the canonical form.
//!
//! ```
//! use go_compat_binary::{uvarint, put_uvarint, MAX_VARINT_LEN64};
//!
//! let mut buf = [0; MAX_VARINT_LEN64];
//! let len = put_uvarint(&mut buf, 300)?;
//! assert_eq!(&buf[..len], &[0xac, 2]);
//! assert_eq!(uvarint(&buf)?, (300, 2));
//! # Ok::<_, Box<dyn std::error::Error>>(())
//! ```

#![no_std]

use core::fmt;

mod stream;
pub use stream::{ReadError, ReadFailure, ReadResult, UvarintDecoder, read_uvarint, read_varint};

/// Maximum number of bytes used to encode a 64-bit varint.
pub const MAX_VARINT_LEN64: usize = 10;

/// Failure to decode a varint from a slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// Go returns a byte count of zero because the slice ends mid-value.
    Incomplete,
    /// Go returns the negated count of bytes inspected before overflow.
    Overflow {
        /// Number of bytes inspected, either ten or eleven.
        bytes_read: usize,
    },
}

/// The destination cannot hold the complete canonical encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BufferTooSmall {
    /// Number of bytes in the canonical encoding.
    pub required: usize,
    /// Number of bytes in the destination.
    pub available: usize,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Incomplete => f.write_str("incomplete varint"),
            Self::Overflow { bytes_read } => write!(f, "varint overflow after {bytes_read} bytes"),
        }
    }
}

impl core::error::Error for DecodeError {}

impl fmt::Display for BufferTooSmall {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "varint requires {} bytes, buffer holds {}",
            self.required, self.available
        )
    }
}

impl core::error::Error for BufferTooSmall {}

/// Number of bytes needed to encode an unsigned value.
#[must_use]
pub const fn encoded_uvarint_len(mut value: u64) -> usize {
    let mut len = 1;
    while value >= 0x80 {
        value >>= 7;
        len += 1;
    }
    len
}

/// Number of bytes needed to encode a signed value.
#[must_use]
pub const fn encoded_varint_len(value: i64) -> usize {
    encoded_uvarint_len(signed_to_uvarint(value))
}

/// Canonical bytes for appending an unsigned varint to a collection.
///
/// ```
/// let mut bytes = vec![1];
/// bytes.extend(go_compat_binary::uvarint_bytes(300));
/// assert_eq!(bytes, [1, 0xac, 2]);
/// ```
pub fn uvarint_bytes(value: u64) -> impl ExactSizeIterator<Item = u8> {
    let len = encoded_uvarint_len(value);
    (0..len).map(move |index| {
        let low = (value >> (7 * index)).to_le_bytes()[0] & 0x7f;
        if index + 1 == len { low } else { low | 0x80 }
    })
}

/// Canonical bytes for appending a signed varint to a collection.
pub fn varint_bytes(value: i64) -> impl ExactSizeIterator<Item = u8> {
    uvarint_bytes(signed_to_uvarint(value))
}

/// Writes Go's `binary.PutUvarint` encoding and returns the bytes written.
///
/// # Errors
///
/// If the destination is too short, returns [`BufferTooSmall`] before writing.
pub fn put_uvarint(dst: &mut [u8], value: u64) -> Result<usize, BufferTooSmall> {
    let bytes = uvarint_bytes(value);
    let required = bytes.len();
    let available = dst.len();
    let Some(dst) = dst.get_mut(..required) else {
        return Err(BufferTooSmall {
            required,
            available,
        });
    };

    for (byte, encoded) in dst.iter_mut().zip(bytes) {
        *byte = encoded;
    }
    Ok(required)
}

/// Writes Go's `binary.PutVarint` encoding and returns the bytes written.
///
/// # Errors
///
/// If the destination is too short, returns [`BufferTooSmall`] before writing.
pub fn put_varint(dst: &mut [u8], value: i64) -> Result<usize, BufferTooSmall> {
    put_uvarint(dst, signed_to_uvarint(value))
}

/// Reads Go's `binary.Uvarint` from a slice, returning the value and length.
///
/// # Errors
///
/// Returns [`DecodeError::Incomplete`] for a truncated value and
/// [`DecodeError::Overflow`] when the encoding exceeds 64 bits. Ten
/// continuation bytes are incomplete if the input ends there. An eleventh
/// byte makes that prefix overflow with a count of eleven.
pub fn uvarint(src: &[u8]) -> Result<(u64, usize), DecodeError> {
    let mut value = 0u64;
    for (index, byte) in src.iter().copied().enumerate() {
        let consumed = index + 1;
        if index == MAX_VARINT_LEN64 {
            return Err(DecodeError::Overflow {
                bytes_read: consumed,
            });
        }
        if byte < 0x80 {
            if consumed == MAX_VARINT_LEN64 && byte > 1 {
                return Err(DecodeError::Overflow {
                    bytes_read: consumed,
                });
            }
            return Ok((value | (u64::from(byte) << (index * 7)), consumed));
        }
        value |= u64::from(byte & 0x7f) << (index * 7);
    }
    Err(DecodeError::Incomplete)
}

/// Reads Go's `binary.Varint` from a slice, returning the value and length.
///
/// # Errors
///
/// Uses the same failure and byte counts as [`uvarint`].
pub fn varint(src: &[u8]) -> Result<(i64, usize), DecodeError> {
    let (encoded, consumed) = uvarint(src)?;
    Ok((uvarint_to_signed(encoded), consumed))
}

const fn uvarint_to_signed(encoded: u64) -> i64 {
    let magnitude = i64::from_ne_bytes((encoded >> 1).to_ne_bytes());
    if encoded & 1 == 0 {
        magnitude
    } else {
        !magnitude
    }
}

const fn signed_to_uvarint(value: i64) -> u64 {
    let magnitude = value.unsigned_abs();
    if value < 0 {
        magnitude.wrapping_shl(1).wrapping_sub(1)
    } else {
        magnitude << 1
    }
}
