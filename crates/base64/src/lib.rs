//! Decode Go `encoding/base64` byte strings, including partial results.
//!
//! Use [`STD`] and [`URL`] for padded input, or [`RAW_STD`] and
//! [`RAW_URL`] when the protocol omits padding. Each decoder ignores
//! carriage returns and line feeds. [`Encoding::strict`] also checks
//! that the unused bits of the last digit are zero.
//!
//! ```
//! use go_compat_base64::{STD, RAW_URL, CorruptInputError, DecodeFailure};
//!
//! assert_eq!(RAW_URL.decode(b"-_8"), Ok(vec![251, 255]));
//! assert_eq!(STD.decode(b"Zg==!"), Err(DecodeFailure {
//!     partial: vec![b'f'],
//!     error: CorruptInputError(4),
//! }));
//! assert_eq!(STD.strict().validate(b"Zh=="), Err(CorruptInputError(2)));
//! ```

#![no_std]

extern crate alloc;

use alloc::vec::Vec;
use core::{error, fmt};

/// The Go `CorruptInputError` offset in the original input, in bytes.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CorruptInputError(pub usize);

impl fmt::Display for CorruptInputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "illegal base64 data at input byte {}", self.0)
    }
}

impl error::Error for CorruptInputError {}

/// The prefix and error returned together by Go's `DecodeString`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DecodeFailure {
    /// Successfully decoded bytes before the error.
    pub partial: Vec<u8>,
    /// The decoder's first error.
    pub error: CorruptInputError,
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

/// One of Go's four predefined encodings, optionally in strict mode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Encoding {
    last_digits: [u8; 2],
    padded: bool,
    strict: bool,
}

/// Go `base64.StdEncoding`, using `+`, `/` and `=` padding.
pub const STD: Encoding = Encoding {
    last_digits: *b"+/",
    padded: true,
    strict: false,
};

/// Go `base64.URLEncoding`, using `-`, `_` and `=` padding.
pub const URL: Encoding = Encoding {
    last_digits: *b"-_",
    ..STD
};

/// Go `base64.RawStdEncoding`, using `+` and `/` without padding.
pub const RAW_STD: Encoding = Encoding {
    padded: false,
    ..STD
};

/// Go `base64.RawURLEncoding`, using `-` and `_` without padding.
pub const RAW_URL: Encoding = Encoding {
    padded: false,
    ..URL
};

impl Encoding {
    /// Require zero unused bits, as in Go's `Encoding.Strict`.
    #[must_use]
    pub const fn strict(self) -> Self {
        Self {
            strict: true,
            ..self
        }
    }

    /// Maximum decoded byte count, as in Go's `Encoding.DecodedLen`.
    #[must_use]
    pub const fn decoded_len(self, len: usize) -> usize {
        let full = len / 4 * 3;
        if self.padded {
            full
        } else {
            full + len % 4 * 6 / 8
        }
    }

    /// Validate input and return its exact decoded length without allocating.
    ///
    /// # Errors
    ///
    /// Returns Go's byte offset for malformed input.
    pub fn validate(self, input: &[u8]) -> Result<usize, CorruptInputError> {
        let mut len = 0;
        self.read(input, |chunk| len += chunk.len())?;
        Ok(len)
    }

    /// Decode a complete string of bytes.
    ///
    /// # Errors
    ///
    /// Returns the decoded prefix and Go's byte offset on failure.
    pub fn decode(self, input: &[u8]) -> Result<Vec<u8>, DecodeFailure> {
        let mut output = Vec::with_capacity(self.decoded_len(input.len()));
        match self.append_decode(&mut output, input) {
            Ok(()) => Ok(output),
            Err(error) => Err(DecodeFailure {
                partial: output,
                error,
            }),
        }
    }

    /// Append the decoded bytes to an existing buffer.
    ///
    /// # Errors
    ///
    /// Leaves the successfully decoded prefix in the buffer and returns
    /// the error offset relative to the start of `input`.
    pub fn append_decode(
        self,
        output: &mut Vec<u8>,
        input: &[u8],
    ) -> Result<(), CorruptInputError> {
        self.read(input, |chunk| output.extend_from_slice(chunk))
    }

    fn digit(self, byte: u8) -> Option<u8> {
        match byte {
            b'A'..=b'Z' => Some(byte - b'A'),
            b'a'..=b'z' => Some(byte - b'a' + 26),
            b'0'..=b'9' => Some(byte - b'0' + 52),
            b if b == self.last_digits[0] => Some(62),
            b if b == self.last_digits[1] => Some(63),
            _ => None,
        }
    }

    fn read(self, raw: &[u8], mut emit: impl FnMut(&[u8])) -> Result<(), CorruptInputError> {
        let mut input = raw
            .iter()
            .copied()
            .enumerate()
            .filter(|(_, b)| !matches!(b, b'\n' | b'\r'));
        let mut group = [0; 4];
        let mut used = 0;
        while let Some((offset, byte)) = input.next() {
            if self.padded && byte == b'=' {
                if used < 2 {
                    return Err(CorruptInputError(offset));
                }
                if used == 2 {
                    let (second, pad) = input.next().ok_or(CorruptInputError(raw.len()))?;
                    if pad != b'=' {
                        return Err(CorruptInputError(second - 1));
                    }
                }
                // Go processes unused bits before reporting trailing data.
                // A complete padded group contributes to the partial result.
                let end = input.next().map_or(raw.len(), |(index, _)| index);
                self.emit_tail(group, used, end, emit)?;
                return if end == raw.len() {
                    Ok(())
                } else {
                    Err(CorruptInputError(end))
                };
            }
            group[used] = self.digit(byte).ok_or(CorruptInputError(offset))?;
            used += 1;
            if used == 4 {
                emit(&unpack(group));
                used = 0;
            }
        }
        if used != 0 {
            if self.padded || used == 1 {
                return Err(CorruptInputError(raw.len() - used));
            }
            self.emit_tail(group, used, raw.len(), emit)?;
        }
        Ok(())
    }

    // Go computes strict offsets from the first trailing byte or EOF,
    // including skipped CR and LF bytes. Only the last digit can have
    // unused bits. Earlier groups can leave stale digits beyond `used`.
    fn emit_tail(
        self,
        group: [u8; 4],
        used: usize,
        end: usize,
        emit: impl FnOnce(&[u8]),
    ) -> Result<(), CorruptInputError> {
        let mask = if used == 2 { 0x0f } else { 0x03 };
        if self.strict && group[used - 1] & mask != 0 {
            return Err(CorruptInputError(end - (4 - used)));
        }
        emit(&unpack(group)[..used - 1]);
        Ok(())
    }
}

fn unpack([a, b, c, d]: [u8; 4]) -> [u8; 3] {
    [a << 2 | b >> 4, b << 4 | c >> 2, c << 6 | d]
}
