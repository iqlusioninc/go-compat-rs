use std::fmt;

/// An invalid `close`.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum CloseError {
    /// Closing a nil channel.
    Nil,
    /// Closing a channel a second time.
    Closed,
}

impl fmt::Display for CloseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nil => "close of nil channel",
            Self::Closed => "close of closed channel",
        })
    }
}

impl std::error::Error for CloseError {}

/// A closed channel rejected a send. The field holds the original value.
#[derive(PartialEq, Eq, Clone, Copy)]
pub struct SendError<T>(pub T);

impl<T> fmt::Debug for SendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SendError(..)")
    }
}

impl<T> fmt::Display for SendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("send on closed channel")
    }
}

impl<T> std::error::Error for SendError<T> {}

/// A nonblocking send failed. Both variants preserve the original value.
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum TrySendError<T> {
    /// No space or waiting receiver, including a nil channel.
    Full(T),
    /// The channel has been closed.
    Closed(T),
}

impl<T> fmt::Debug for TrySendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Full(_) => "Full(..)",
            Self::Closed(_) => "Closed(..)",
        })
    }
}

impl<T> fmt::Display for TrySendError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Full(_) => "send would block",
            Self::Closed(_) => "send on closed channel",
        })
    }
}

impl<T> std::error::Error for TrySendError<T> {}

/// Failure of a nonblocking receive.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum TryRecvError {
    /// No message is ready, including on a nil channel.
    Empty,
    /// The channel is closed and has no remaining buffered messages.
    Closed,
}

impl fmt::Display for TryRecvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Empty => "receive would block",
            Self::Closed => "receive on drained channel",
        })
    }
}

impl std::error::Error for TryRecvError {}
