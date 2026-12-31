//! Bounded Go-style channels with explicit close and atomic selection.
//!
//! Each clone of a [`Channel`] can send, receive and close. Capacity zero
//! pairs one sender with one receiver. Positive capacities bound a FIFO.
//! Dropping a handle leaves the channel open. Nil channels are never ready.
//!
//! `recv` represents Go's `value, ok := <-ch` as `Option<T>`. On close
//! the buffer drains before the first `None`. Invalid sends and closes
//! return errors with Go's diagnostics.
//!
//! ```
//! use go_compat_channel::{Channel, Select};
//!
//! let jobs = Channel::new(2);
//! let stop = Channel::<()>::new(0);
//! jobs.send(42)?;
//! let job = Select::new()
//!     .recv(&jobs, |job| job)
//!     .recv(&stop, |_| None)
//!     .wait();
//! assert_eq!(job, Some(42));
//! jobs.close()?;
//! assert_eq!(jobs.recv(), None);
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! Blocking operations park the calling thread. The optional `tokio`
//! feature adds async waits. When racing external cancellation, retain
//! a [`Pending`] handle to recover a match that already committed.

mod errors;
mod queue;
mod select;

use std::convert::identity;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

pub use errors::{CloseError, SendError, TryRecvError, TrySendError};
use queue::{ChannelState, Direction, Status};
pub use select::{Pending, Select};

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A multi-producer, multi-consumer channel. Clones share the same queue.
/// Default is a nil channel. Use [`new(0)`](Self::new) for a live rendezvous.
pub struct Channel<T> {
    inner: Option<Arc<ChannelState<T>>>,
}

impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl<T> Default for Channel<T> {
    fn default() -> Self {
        Self::nil()
    }
}

impl<T> Channel<T> {
    /// Create a live channel. Its buffer grows as values arrive.
    #[must_use]
    pub fn new(capacity: usize) -> Self {
        Self {
            inner: Some(Arc::new(ChannelState::new(capacity))),
        }
    }

    /// A nil channel blocks indefinitely on send and receive.
    /// This disables its cases in a [`Select`].
    #[must_use]
    pub const fn nil() -> Self {
        Self { inner: None }
    }

    /// Whether this is the nil handle.
    #[must_use]
    pub const fn is_nil(&self) -> bool {
        self.inner.is_none()
    }

    /// Number of buffer slots, zero for both rendezvous and nil channels.
    #[must_use]
    pub fn capacity(&self) -> usize {
        self.inner.as_ref().map_or(0, |channel| channel.capacity)
    }

    /// A snapshot of the buffered length. Excludes blocked senders.
    #[must_use]
    pub fn len(&self) -> usize {
        self.inner.as_ref().map_or(0, |channel| channel.len())
    }

    /// Whether there are no buffered values. A waiting sender or a close
    /// can still make [`try_recv`](Self::try_recv) ready.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Close the channel and release all blocked operations.
    ///
    /// # Errors
    /// Returns [`CloseError`] for a nil or previously closed channel.
    pub fn close(&self) -> Result<(), CloseError> {
        self.inner.as_ref().ok_or(CloseError::Nil)?.close()
    }

    /// Try one send without waiting for space or a receiver.
    ///
    /// # Errors
    /// Returns the input when the channel is closed or not ready.
    pub fn try_send(&self, value: T) -> Result<(), TrySendError<T>> {
        let mut slot = Some(value);
        let result = self
            .inner
            .as_ref()
            .and_then(|c| c.try_transfer(Direction::Send, &mut slot));
        match (result, slot) {
            (Some(Status::Transferred), None) => Ok(()),
            (Some(Status::Closed), Some(v)) => Err(TrySendError::Closed(v)),
            (None, Some(v)) => Err(TrySendError::Full(v)),
            _ => unreachable!("only a successful send consumes the value"),
        }
    }

    /// Try one receive without waiting for a sender.
    ///
    /// # Errors
    /// Returns [`TryRecvError::Empty`] when not ready, or
    /// [`TryRecvError::Closed`] after the closed channel has drained.
    pub fn try_recv(&self) -> Result<T, TryRecvError> {
        let mut slot = None;
        let result = self
            .inner
            .as_ref()
            .and_then(|c| c.try_transfer(Direction::Receive, &mut slot));
        match (result, slot) {
            (Some(Status::Transferred), Some(value)) => Ok(value),
            (Some(Status::Closed), None) => Err(TryRecvError::Closed),
            (None, None) => Err(TryRecvError::Empty),
            _ => unreachable!("only a successful receive supplies a value"),
        }
    }
}

impl<T: Send> Channel<T> {
    /// Wait for a receiver or an available buffer slot.
    ///
    /// # Errors
    /// Returns the unsent value if the channel closes.
    pub fn send(&self, value: T) -> Result<(), SendError<T>> {
        match self.try_send(value) {
            Ok(()) => Ok(()),
            Err(TrySendError::Closed(v)) => Err(SendError(v)),
            Err(TrySendError::Full(v)) => Select::new().send(self, v, identity).wait(),
        }
    }

    /// Wait for a value. Returns `None` after the closed channel has drained.
    pub fn recv(&self) -> Option<T> {
        match self.try_recv() {
            Ok(value) => Some(value),
            Err(TryRecvError::Closed) => None,
            Err(TryRecvError::Empty) => Select::new().recv(self, identity).wait(),
        }
    }

    /// Receive until the channel closes and drains, like Go's `range ch`.
    #[must_use]
    pub fn iter(&self) -> Iter<'_, T> {
        Iter(self)
    }

    /// Asynchronous send. See [`Pending`] for cancellation after a match.
    ///
    /// # Errors
    /// Returns the unsent value if the channel closes.
    #[cfg(feature = "tokio")]
    pub async fn send_async(&self, value: T) -> Result<(), SendError<T>> {
        Select::new().send(self, value, identity).wait_async().await
    }

    /// Asynchronous receive. A match commits before the task wakes. When
    /// racing other futures use [`Pending::ready`] and [`Pending::cancel`].
    #[cfg(feature = "tokio")]
    pub async fn recv_async(&self) -> Option<T> {
        Select::new().recv(self, identity).wait_async().await
    }
}

impl<'a, T: Send> IntoIterator for &'a Channel<T> {
    type Item = T;
    type IntoIter = Iter<'a, T>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

/// Blocking iterator over a borrowed channel.
pub struct Iter<'a, T>(&'a Channel<T>);

impl<T: Send> Iterator for Iter<'_, T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.0.recv()
    }
}
