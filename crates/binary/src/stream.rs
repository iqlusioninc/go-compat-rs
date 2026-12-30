use core::{convert::Infallible, fmt, ops::ControlFlow};

use crate::{MAX_VARINT_LEN64, uvarint_to_signed};

/// Why a Go-style streamed varint did not finish successfully.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReadError<E> {
    /// The stream ended before the first byte.
    Eof,
    /// The stream ended after a continuation byte.
    UnexpectedEof,
    /// The encoding was out of range at the tenth byte.
    Overflow,
    /// A non-EOF error returned by the byte reader.
    Reader(E),
}

impl<E: fmt::Display> fmt::Display for ReadError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof => f.write_str("EOF"),
            Self::UnexpectedEof => f.write_str("unexpected EOF"),
            Self::Overflow => f.write_str("binary: varint overflows a 64-bit integer"),
            Self::Reader(error) => error.fmt(f),
        }
    }
}

/// The partial value and progress of a streamed varint that failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadFailure<T, E = Infallible> {
    /// The partial value returned by Go, including sign decoding for signed reads.
    pub partial: T,
    /// Number of bytes consumed before returning the error.
    pub bytes_read: usize,
    /// Reason for stopping.
    pub error: ReadError<E>,
}

impl<T, E: fmt::Display> fmt::Display for ReadFailure<T, E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.error.fmt(f)
    }
}

impl<T: fmt::Debug, E: core::error::Error + 'static> core::error::Error for ReadFailure<T, E> {
    fn source(&self) -> Option<&(dyn core::error::Error + 'static)> {
        match &self.error {
            ReadError::Reader(error) => Some(error),
            _ => None,
        }
    }
}

/// A streamed value with its consumed byte count or partial failure.
pub type ReadResult<T, E = Infallible> = Result<(T, usize), ReadFailure<T, E>>;

/// Incremental decoder for Go's `binary.ReadUvarint`.
///
/// Feed exactly one byte at a time until [`ControlFlow::Break`]. The
/// decoder consumes its state on each call and yields it back only when
/// more input is needed.
#[derive(Debug, Default)]
pub struct UvarintDecoder {
    value: u64,
    bytes_read: usize,
}

impl UvarintDecoder {
    /// Creates a decoder positioned before the first byte.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            value: 0,
            bytes_read: 0,
        }
    }

    /// Processes one byte. The tenth byte always finishes the decode.
    pub fn push(mut self, byte: u8) -> ControlFlow<ReadResult<u64>, Self> {
        let shift = self.bytes_read * 7;
        self.bytes_read += 1;
        if byte < 0x80 {
            if self.bytes_read == MAX_VARINT_LEN64 && byte > 1 {
                return ControlFlow::Break(Err(self.failure(ReadError::Overflow)));
            }
            self.value |= u64::from(byte) << shift;
            return ControlFlow::Break(Ok((self.value, self.bytes_read)));
        }

        self.value |= u64::from(byte & 0x7f) << shift;
        if self.bytes_read == MAX_VARINT_LEN64 {
            return ControlFlow::Break(Err(self.failure(ReadError::Overflow)));
        }
        ControlFlow::Continue(self)
    }

    /// Reports end of input when the decoder still needs another byte.
    #[must_use]
    pub fn finish(self) -> ReadFailure<u64> {
        self.failure(self.eof_error())
    }

    fn eof_error<E>(&self) -> ReadError<E> {
        if self.bytes_read == 0 {
            ReadError::Eof
        } else {
            ReadError::UnexpectedEof
        }
    }

    fn failure<E>(&self, error: ReadError<E>) -> ReadFailure<u64, E> {
        ReadFailure {
            partial: self.value,
            bytes_read: self.bytes_read,
            error,
        }
    }
}

/// Reads Go's `binary.ReadUvarint` with an arbitrary synchronous byte source.
///
/// The closure returns `Ok(Some(byte))` for data, `Ok(None)` for EOF, and
/// `Err(error)` for other reader errors. It is never called after a complete
/// value or after the tenth byte. Non-minimal encodings are accepted.
///
/// ```
/// use core::convert::Infallible;
/// use go_compat_binary::read_uvarint;
///
/// let mut input = [0xac, 2, 9].into_iter();
/// let (value, len) = read_uvarint(|| Ok::<_, Infallible>(input.next()))?;
/// assert_eq!((value, len), (300, 2));
/// assert_eq!(input.next(), Some(9));
/// # Ok::<_, Box<dyn std::error::Error>>(())
/// ```
///
/// # Errors
///
/// Reports EOF, unexpected EOF, overflow, or the reader's error. Every
/// failure includes the partial value and number of bytes already read.
pub fn read_uvarint<E>(mut next: impl FnMut() -> Result<Option<u8>, E>) -> ReadResult<u64, E> {
    let mut decoder = UvarintDecoder::new();
    loop {
        let byte = match next() {
            Ok(Some(byte)) => byte,
            Ok(None) => return Err(decoder.failure(decoder.eof_error())),
            Err(error) => return Err(decoder.failure(ReadError::Reader(error))),
        };
        match decoder.push(byte) {
            ControlFlow::Continue(more) => decoder = more,
            ControlFlow::Break(result) => return result.map_err(widen_error),
        }
    }
}

/// Reads Go's `binary.ReadVarint` with an arbitrary synchronous byte source.
///
/// # Errors
///
/// Like [`read_uvarint`], with Go's signed conversion applied to the
/// value and to every partial value on failure.
pub fn read_varint<E>(next: impl FnMut() -> Result<Option<u8>, E>) -> ReadResult<i64, E> {
    match read_uvarint(next) {
        Ok((value, bytes_read)) => Ok((uvarint_to_signed(value), bytes_read)),
        Err(failure) => Err(ReadFailure {
            partial: uvarint_to_signed(failure.partial),
            bytes_read: failure.bytes_read,
            error: failure.error,
        }),
    }
}

fn widen_error<E>(failure: ReadFailure<u64>) -> ReadFailure<u64, E> {
    let error = match failure.error {
        ReadError::Eof => ReadError::Eof,
        ReadError::UnexpectedEof => ReadError::UnexpectedEof,
        ReadError::Overflow => ReadError::Overflow,
        ReadError::Reader(never) => match never {},
    };
    ReadFailure {
        partial: failure.partial,
        bytes_read: failure.bytes_read,
        error,
    }
}
