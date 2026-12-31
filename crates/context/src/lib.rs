//! Go-style cancellation, deadlines, and causes.
//!
//! A parent cancels its live descendants. The first cancellation of each
//! context determines both its status and its cause. Cancellation is explicit
//! and dropping a handle does not trigger it. Enable `channel` for a
//! `SelectContextExt::done` case alongside typed sends and receives.
//! Enable `tokio` for async waits.
//!
//! Async wakers and cancellation-cause destructors should return promptly.
//! A panic while notifying an async waiter or discarding a scheduled cause
//! does not interrupt cancellation delivery. The deadline worker also
//! contains unwinding panics from firing a deadline. Cause destructors run
//! by other operations, such as dropping the last handle to a canceled
//! context, can panic on the calling thread.
//!
//! ```
//! use go_compat_context::{Context, Error};
//!
//! let (parent, cancel) = Context::background().with_cancel();
//! let (child, _) = parent.with_cancel();
//! cancel.cancel();
//! assert_eq!(child.err(), Some(Error::Canceled));
//! ```

#[cfg(feature = "channel")]
mod channel;
mod state;
mod timer;

use std::error::Error as StdError;
use std::fmt;
use std::io;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

#[cfg(feature = "channel")]
pub use channel::SelectContextExt;
use state::{DeadlineAction, Registration};

/// A shared cancellation cause.
pub type Cause = Arc<dyn StdError + Send + Sync>;

/// The cancellation status returned by a context.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Error {
    /// A cancel operation ended the context.
    Canceled,
    /// The context's deadline elapsed.
    DeadlineExceeded,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Canceled => "context canceled",
            Self::DeadlineExceeded => "context deadline exceeded",
        })
    }
}

impl StdError for Error {}

#[derive(Clone)]
struct Cancellation {
    error: Error,
    cause: Cause,
}

impl Cancellation {
    fn new(error: Error, cause: Option<Cause>) -> Self {
        Self {
            error,
            cause: cause.unwrap_or_else(|| Arc::new(error)),
        }
    }
}

/// A clonable context carrying cancellation and an optional deadline.
#[derive(Clone, Default)]
pub struct Context {
    registration: Option<Arc<Registration>>,
}

impl Context {
    /// Returns an empty context with no deadline or cancellation.
    #[must_use]
    pub const fn background() -> Self {
        Self { registration: None }
    }

    /// Returns an empty context for code whose parent context is undecided.
    #[must_use]
    pub const fn todo() -> Self {
        Self::background()
    }

    /// Derives a cancellable child and its cancel handle.
    #[must_use]
    pub fn with_cancel(&self) -> (Self, Cancel) {
        let registration = self.child(self.deadline(), &DeadlineAction::None);
        Self::with_cancel_handle(registration)
    }

    /// Derives a child whose cancel handle can record a custom cause.
    #[must_use]
    pub fn with_cancel_cause(&self) -> (Self, CancelCause) {
        let registration = self.child(self.deadline(), &DeadlineAction::None);
        (
            Self {
                registration: Some(Arc::clone(&registration)),
            },
            CancelCause { registration },
        )
    }

    /// Derives a child whose deadline is at most `deadline`.
    ///
    /// # Errors
    ///
    /// Returns an error if the shared deadline thread cannot be started.
    pub fn with_deadline(&self, deadline: Instant) -> io::Result<(Self, Cancel)> {
        self.with_deadline_cause(deadline, None)
    }

    /// Derives a child that records `cause` when its own deadline expires.
    ///
    /// A call to the returned cancel handle records [`Error::Canceled`].
    /// If the parent's deadline is earlier, its cancellation supplies the cause.
    ///
    /// # Errors
    ///
    /// Returns an error if the shared deadline thread cannot be started.
    pub fn with_deadline_cause(
        &self,
        deadline: Instant,
        cause: Option<Cause>,
    ) -> io::Result<(Self, Cancel)> {
        let inherited = self.deadline().filter(|parent| *parent < deadline);
        let action = if inherited.is_some() || self.err().is_some() {
            DeadlineAction::None
        } else {
            let cancellation = Cancellation::new(Error::DeadlineExceeded, cause);
            if deadline <= Instant::now() {
                DeadlineAction::Elapsed(cancellation)
            } else {
                DeadlineAction::Scheduled {
                    deadline,
                    cancellation,
                    queue: timer::queue()?,
                }
            }
        };
        let registration = self.child(Some(inherited.unwrap_or(deadline)), &action);
        Ok(Self::with_cancel_handle(registration))
    }

    /// Derives a child whose deadline is at most `timeout` from now.
    ///
    /// # Errors
    ///
    /// Returns an error if the deadline cannot be represented by [`Instant`]
    /// or the shared deadline thread cannot be started.
    pub fn with_timeout(&self, timeout: Duration) -> io::Result<(Self, Cancel)> {
        self.with_timeout_cause(timeout, None)
    }

    /// Derives a child that records `cause` when its own timeout expires.
    ///
    /// The timeout uses the monotonic system clock.
    ///
    /// # Errors
    ///
    /// Returns an error if the deadline cannot be represented by [`Instant`]
    /// or the shared deadline thread cannot be started.
    pub fn with_timeout_cause(
        &self,
        timeout: Duration,
        cause: Option<Cause>,
    ) -> io::Result<(Self, Cancel)> {
        let deadline = Instant::now().checked_add(timeout).ok_or_else(|| {
            io::Error::new(io::ErrorKind::InvalidInput, "context timeout overflow")
        })?;
        self.with_deadline_cause(deadline, cause)
    }

    /// Returns a context detached from its parent's cancellation and deadline.
    #[must_use]
    pub const fn without_cancel(&self) -> Self {
        Self::background()
    }

    /// Returns the effective deadline, if any.
    #[must_use]
    pub fn deadline(&self) -> Option<Instant> {
        self.registration.as_ref().and_then(|inner| inner.deadline)
    }

    /// Returns a wait handle if this context can be canceled.
    #[must_use]
    pub fn done(&self) -> Option<Done> {
        Some(Done {
            registration: Arc::clone(self.registration.as_ref()?),
        })
    }

    /// Returns the cancellation status, if cancellation has occurred.
    ///
    /// Before returning a status, any existing `done` selection case
    /// has received the close or lost to an earlier operation.
    #[must_use]
    pub fn err(&self) -> Option<Error> {
        self.registration.as_ref()?.signal.err()
    }

    /// Returns the first cancellation cause, if cancellation has occurred.
    ///
    /// If no custom cause was supplied, the cause is the [`Error`] status.
    #[must_use]
    pub fn cause(&self) -> Option<Cause> {
        self.registration.as_ref()?.signal.cause()
    }

    /// Block until cancellation and return the status.
    ///
    /// Like a receive from Go's `ctx.Done()`, this waits forever on
    /// background and detached contexts. Check [`Self::done`] to skip
    /// waiting when cancellation is disabled.
    #[must_use]
    pub fn wait(&self) -> Error {
        match &self.registration {
            Some(inner) => inner.signal.wait(),
            None => loop {
                std::thread::park();
            },
        }
    }

    /// Wait asynchronously until cancellation and return the status.
    ///
    /// This future stays pending when cancellation is disabled, so
    /// background and detached contexts never win a cancellation race.
    #[cfg(feature = "tokio")]
    pub async fn wait_async(&self) -> Error {
        match &self.registration {
            Some(inner) => inner.signal.wait_async().await,
            None => std::future::pending().await,
        }
    }

    fn child(&self, deadline: Option<Instant>, action: &DeadlineAction) -> Arc<Registration> {
        Registration::child(self.registration.as_deref(), deadline, action)
    }

    fn with_cancel_handle(registration: Arc<Registration>) -> (Self, Cancel) {
        (
            Self {
                registration: Some(Arc::clone(&registration)),
            },
            Cancel { registration },
        )
    }
}

/// A clonable handle that cancels its context explicitly.
#[derive(Clone)]
pub struct Cancel {
    registration: Arc<Registration>,
}

impl Cancel {
    /// Cancels the context and its connected descendants.
    ///
    /// Repeated calls preserve the first cancellation.
    pub fn cancel(&self) {
        self.registration
            .cancel(&Cancellation::new(Error::Canceled, None));
    }
}

/// A clonable handle that can supply a cancellation cause.
#[derive(Clone)]
pub struct CancelCause {
    registration: Arc<Registration>,
}

impl CancelCause {
    /// Cancels the context and its connected descendants with `cause`.
    ///
    /// `None` supplies the default [`Error::Canceled`] cause. Repeated calls
    /// preserve the first cancellation.
    pub fn cancel(&self, cause: Option<Cause>) {
        self.registration
            .cancel(&Cancellation::new(Error::Canceled, cause));
    }
}

/// A clonable, one-shot cancellation notification.
#[derive(Clone)]
pub struct Done {
    registration: Arc<Registration>,
}

impl Done {
    /// Reports whether cancellation has occurred.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        self.registration.signal.err().is_some()
    }

    /// Blocks until cancellation and returns the cancellation status.
    #[must_use]
    pub fn wait(&self) -> Error {
        self.registration.signal.wait()
    }

    /// Waits asynchronously for cancellation and returns the status.
    ///
    /// Available with the `tokio` feature.
    #[cfg(feature = "tokio")]
    pub async fn wait_async(&self) -> Error {
        self.registration.signal.wait_async().await
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn suppress_unwind(operation: impl FnOnce()) {
    use std::panic::{AssertUnwindSafe, catch_unwind};

    if let Err(payload) = catch_unwind(AssertUnwindSafe(operation)) {
        // A custom panic payload can itself panic on drop. Keep that
        // second payload from unwinding through the delivery path.
        if let Err(second) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
            std::mem::forget(second);
        }
    }
}
