//! Decode Go `encoding/hex` from byte strings.
//!
//! Both cases of ASCII hexadecimal digits are accepted. Input is examined
//! in byte order. A final invalid byte takes precedence over odd length.

//!
//! ```
//! use go_compat_hex::{decode, validate, DecodeError, DecodeFailure};
//!
//! assert_eq!(validate(b"00Ff"), Ok(2));
//! assert_eq!(decode(b"00Ff!"), Err(DecodeFailure {
//!     partial: vec![0, 255],
//!     error: DecodeError::InvalidByte(b'!'),
//! }));
//! ```

#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use core::{error, fmt};

/// A Go hex decoding error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    /// The first byte that is not an ASCII hexadecimal digit.
    InvalidByte(u8),
    /// The input ended with one unpaired hex digit.
    OddLength,
}

impl fmt::Display for DecodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::OddLength => f.write_str("encoding/hex: odd length hex string"),
            Self::InvalidByte(byte) => {
                write!(f, "encoding/hex: invalid byte: U+{byte:04X}")?;
                // Go's %#U appends printable runes. These are exactly the
                // printable code points among the 256 possible byte values.
                if matches!(byte, 0x20..=0x7e | 0xa1..=0xac | 0xae..=0xff) {
                    write!(f, " '{}'", char::from(byte))?;
                }
                Ok(())
            }
        }
    }
}

impl error::Error for DecodeError {}

/// A decoding failure with the bytes from complete pairs before the error.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeFailure {
    /// Bytes decoded before the failure.
    pub partial: Vec<u8>,
    /// Why decoding stopped.
    pub error: DecodeError,
}

impl fmt::Display for DecodeFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl error::Error for DecodeFailure {
    fn source(&self) -> Option<&(dyn error::Error + 'static)> {
        Some(&self.error)
    }
}

/// Checks hex input without allocating and returns the decoded length.
///
/// # Errors
///
/// Returns the first invalid byte or reports a trailing unpaired digit.
pub fn validate(input: &[u8]) -> Result<usize, DecodeError> {
    read(input, |_| {})?;
    Ok(input.len() / 2)
}

/// Decodes bytes as in Go's `encoding/hex.DecodeString`.
///
/// # Errors
///
/// On malformed input, returns the complete decoded prefix and its error.
pub fn decode(input: &[u8]) -> Result<Vec<u8>, DecodeFailure> {
    let mut output = Vec::with_capacity(input.len() / 2);
    match read(input, |byte| output.push(byte)) {
        Ok(()) => Ok(output),
        Err(error) => Err(DecodeFailure {
            partial: output,
            error,
        }),
    }
}

fn read(input: &[u8], mut put: impl FnMut(u8)) -> Result<(), DecodeError> {
    let (pairs, tail) = input.as_chunks::<2>();
    for &[high, low] in pairs {
        put((digit(high)? << 4) | digit(low)?);
    }
    if let Some(&digit_byte) = tail.first() {
        digit(digit_byte)?;
        return Err(DecodeError::OddLength);
    }
    Ok(())
}

fn digit(byte: u8) -> Result<u8, DecodeError> {
    match byte {
        b'0'..=b'9' => Ok(byte - b'0'),
        b'a'..=b'f' => Ok(byte - b'a' + 10),
        b'A'..=b'F' => Ok(byte - b'A' + 10),
        _ => Err(DecodeError::InvalidByte(byte)),
    }
}
