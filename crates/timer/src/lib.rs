//! Channel-style timers and tickers for the default timer behavior of Go 1.26.
//!
//! Durations passed to constructors and resets are signed nanoseconds, as in
//! Go's `time.Duration`. Receives return the scheduled monotonic timestamp as
//! a [`Duration`]. System timers share a process-local origin. Timers created
//! with a [`ManualClock`] measure time since that clock was created.
//!
//! ```
//! use go_compat_timer::{ManualClock, Timer};
//! use std::time::Duration;
//!
//! let clock = ManualClock::new();
//! let timer = Timer::with_clock(5, &clock);
//! assert_eq!(timer.try_recv(), None);
//! clock.advance(Duration::from_nanos(8));
//! assert!(timer.reset(4));
//! assert_eq!(timer.try_recv(), None);
//! clock.advance(Duration::from_nanos(4));
//! assert_eq!(timer.try_recv(), Some(Duration::from_nanos(12)));
//! assert!(!timer.stop());
//! ```
//!
//! Each receive removes one event. A reset replaces the schedule immediately,
//! even if the old deadline had already passed. Stopping leaves the receiver
//! open for a future reset. Timers do not spawn threads. The optional `tokio`
//! feature adds async receives that can share a timer with blocking receivers.
//! Async notifications run on the thread updating the schedule or advancing
//! the clock, so a panic in a custom waker propagates to that caller.

use std::error::Error;
use std::fmt;
use std::num::NonZeroU64;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

/// A monotonic clock that starts at zero and advances under caller control.
///
/// Clones refer to the same clock. Advancing it wakes blocked receivers for
/// timers and tickers using that clock. Elapsed time spans zero through
/// [`Duration::MAX`], a wider range than Go's signed nanosecond count.
#[derive(Clone, Debug)]
pub struct ManualClock(Arc<Clock>);

impl ManualClock {
    /// Creates a clock at zero elapsed time.
    #[must_use]
    pub fn new() -> Self {
        Self(Arc::new(Clock::new(Source::Manual(Duration::ZERO))))
    }

    /// Returns the clock's elapsed time.
    #[must_use]
    pub fn now(&self) -> Duration {
        self.0.source().now()
    }

    /// Moves the clock forward and returns its new elapsed time.
    ///
    /// Advancement saturates at [`Duration::MAX`].
    #[expect(
        clippy::must_use_candidate,
        reason = "advancement changes the clock and callers may ignore the new time"
    )]
    pub fn advance(&self, amount: Duration) -> Duration {
        let now = {
            let mut source = self.0.source();
            let now = source.now().saturating_add(amount);
            *source = Source::Manual(now);
            now
        };
        self.0.signal_change();
        now
    }
}

impl Default for ManualClock {
    fn default() -> Self {
        Self::new()
    }
}

/// A one-shot timer with the stop and reset behavior of Go's `time.Timer`.
#[derive(Debug)]
pub struct Timer(Receiver);

impl Timer {
    /// Starts a timer using the system monotonic clock.
    ///
    /// A nonpositive delay makes the event immediately available.
    #[must_use]
    pub fn new(delay_nanos: i64) -> Self {
        Self::with_source(delay_nanos, Arc::new(Clock::new(Source::System)))
    }

    /// Starts a timer on a caller-controlled clock.
    #[must_use]
    pub fn with_clock(delay_nanos: i64, clock: &ManualClock) -> Self {
        Self::with_source(delay_nanos, Arc::clone(&clock.0))
    }

    fn with_source(delay_nanos: i64, clock: Arc<Clock>) -> Self {
        Self(Receiver::new(nonnegative(delay_nanos), None, clock))
    }

    /// Cancels the schedule and returns whether an unread event was armed.
    ///
    /// A receiver that takes an event after this call returns can only see
    /// a timestamp from a subsequent reset.
    #[must_use]
    pub fn stop(&self) -> bool {
        self.0.stop()
    }

    /// Schedules a new event and returns whether an unread event was armed.
    ///
    /// The delay starts at the clock's current time. A nonpositive delay
    /// makes the new event immediately available. The old event is discarded.
    #[must_use]
    pub fn reset(&self, delay_nanos: i64) -> bool {
        self.0.reset(nonnegative(delay_nanos), None)
    }

    /// Takes the scheduled timestamp if the event is due.
    #[must_use]
    pub fn try_recv(&self) -> Option<Duration> {
        self.0.try_recv()
    }

    /// Blocks the current thread until it can take a scheduled timestamp.
    ///
    /// After an event is taken or the timer is stopped, a receive waits for a
    /// reset that makes another event available.
    #[must_use]
    pub fn recv(&self) -> Duration {
        self.0.recv()
    }

    /// Waits asynchronously until it can take a scheduled timestamp.
    ///
    /// Dropping a pending future leaves the schedule intact. System timers
    /// use real monotonic time. When Tokio time is paused, use a
    /// [`ManualClock`] and advance it explicitly.
    ///
    /// # Panics
    ///
    /// Waiting on a future system deadline requires a Tokio runtime with
    /// time enabled.
    #[cfg(feature = "tokio")]
    pub async fn recv_async(&self) -> Duration {
        self.0.recv_async().await
    }
}

/// A periodic timer with the stop and reset behavior of Go's `time.Ticker`.
///
/// A delayed receiver takes the earliest unread scheduled timestamp. The
/// ticker skips any other deadlines through the time of receipt, then
/// resumes at the next deadline on its original cadence.
///
/// ```
/// use go_compat_timer::{ManualClock, Ticker};
/// use std::time::Duration;
///
/// let clock = ManualClock::new();
/// let ticker = Ticker::with_clock(4, &clock)?;
/// clock.advance(Duration::from_nanos(10));
/// assert_eq!(ticker.try_recv(), Some(Duration::from_nanos(4)));
/// assert_eq!(ticker.try_recv(), None);
/// clock.advance(Duration::from_nanos(2));
/// assert_eq!(ticker.try_recv(), Some(Duration::from_nanos(12)));
/// # Ok::<(), go_compat_timer::InvalidPeriod>(())
/// ```
#[derive(Debug)]
pub struct Ticker(Receiver);

impl Ticker {
    /// Starts a ticker using the system monotonic clock.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPeriod`] if the period is zero or negative.
    pub fn new(period_nanos: i64) -> Result<Self, InvalidPeriod> {
        let period = positive(period_nanos)?;
        Ok(Self(Receiver::new(
            period.get(),
            Some(period),
            Arc::new(Clock::new(Source::System)),
        )))
    }

    /// Starts a ticker on a caller-controlled clock.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPeriod`] if the period is zero or negative.
    pub fn with_clock(period_nanos: i64, clock: &ManualClock) -> Result<Self, InvalidPeriod> {
        let period = positive(period_nanos)?;
        Ok(Self(Receiver::new(
            period.get(),
            Some(period),
            Arc::clone(&clock.0),
        )))
    }

    /// Cancels the schedule. Receives wait for a subsequent reset.
    pub fn stop(&self) {
        self.0.stop();
    }

    /// Replaces the schedule so that the next event is due after the new period.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidPeriod`] if the period is zero or negative.
    pub fn reset(&self, period_nanos: i64) -> Result<(), InvalidPeriod> {
        let period = positive(period_nanos)?;
        self.0.reset(period.get(), Some(period));
        Ok(())
    }

    /// Takes the next scheduled timestamp if an event is due.
    #[must_use]
    pub fn try_recv(&self) -> Option<Duration> {
        self.0.try_recv()
    }

    /// Blocks the current thread until it can take a scheduled timestamp.
    #[must_use]
    pub fn recv(&self) -> Duration {
        self.0.recv()
    }

    /// Waits asynchronously until it can take a scheduled timestamp.
    ///
    /// Dropping a pending future leaves the schedule intact. System timers
    /// use real monotonic time. When Tokio time is paused, use a
    /// [`ManualClock`] and advance it explicitly.
    ///
    /// # Panics
    ///
    /// Waiting on a future system deadline requires a Tokio runtime with
    /// time enabled.
    #[cfg(feature = "tokio")]
    pub async fn recv_async(&self) -> Duration {
        self.0.recv_async().await
    }
}

/// A ticker period was zero or negative.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct InvalidPeriod;

impl fmt::Display for InvalidPeriod {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.write_str("ticker period must be positive")
    }
}

impl Error for InvalidPeriod {}

fn nonnegative(nanos: i64) -> u64 {
    u64::try_from(nanos).unwrap_or_default()
}

fn positive(nanos: i64) -> Result<NonZeroU64, InvalidPeriod> {
    NonZeroU64::new(nonnegative(nanos)).ok_or(InvalidPeriod)
}

#[derive(Debug)]
enum Source {
    System,
    Manual(Duration),
}

impl Source {
    fn now(&self) -> Duration {
        static ORIGIN: OnceLock<Instant> = OnceLock::new();
        match self {
            Self::System => ORIGIN.get_or_init(Instant::now).elapsed(),
            Self::Manual(now) => *now,
        }
    }
}

#[derive(Debug)]
struct Clock {
    source: Mutex<Source>,
    changed: Condvar,
    #[cfg(feature = "tokio")]
    notified: tokio::sync::Notify,
}

impl Clock {
    fn new(source: Source) -> Self {
        Self {
            source: Mutex::new(source),
            changed: Condvar::new(),
            #[cfg(feature = "tokio")]
            notified: tokio::sync::Notify::new(),
        }
    }

    fn source(&self) -> MutexGuard<'_, Source> {
        self.source.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn signal_change(&self) {
        self.changed.notify_all();
        #[cfg(feature = "tokio")]
        self.notified.notify_waiters();
    }
}

#[derive(Debug)]
struct Alarm {
    deadline_nanos: u128,
    period: Option<NonZeroU64>,
}

enum Status {
    Ready(Duration),
    Wait(Option<Duration>),
}

#[derive(Debug)]
struct Receiver {
    clock: Arc<Clock>,
    // Hold the source mutex while accessing the alarm. A blocking receiver
    // releases that mutex as it enters the condition-variable wait, so a
    // reschedule or manual advance cannot be lost between poll and wait.
    alarm: Mutex<Option<Alarm>>,
}

impl Receiver {
    fn new(delay_nanos: u64, period: Option<NonZeroU64>, clock: Arc<Clock>) -> Self {
        let deadline_nanos = clock.source().now().as_nanos() + u128::from(delay_nanos);
        Self {
            clock,
            alarm: Mutex::new(Some(Alarm {
                deadline_nanos,
                period,
            })),
        }
    }

    fn alarm(&self) -> MutexGuard<'_, Option<Alarm>> {
        self.alarm.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn stop(&self) -> bool {
        let was_armed = {
            let _source = self.clock.source();
            self.alarm().take().is_some()
        };
        if was_armed {
            self.clock.signal_change();
        }
        was_armed
    }

    fn reset(&self, delay_nanos: u64, period: Option<NonZeroU64>) -> bool {
        let was_armed = {
            let source = self.clock.source();
            let deadline_nanos = source.now().as_nanos() + u128::from(delay_nanos);
            self.alarm()
                .replace(Alarm {
                    deadline_nanos,
                    period,
                })
                .is_some()
        };
        self.clock.signal_change();
        was_armed
    }

    fn poll(&self, source: &Source) -> Status {
        let mut current = self.alarm();
        let Some(alarm) = current.as_mut() else {
            return Status::Wait(None);
        };
        let now_nanos = source.now().as_nanos();
        let deadline_nanos = alarm.deadline_nanos;
        if deadline_nanos > now_nanos {
            let wait = match source {
                Source::System => Some(duration_from_nanos(deadline_nanos - now_nanos)),
                Source::Manual(_) => None,
            };
            return Status::Wait(wait);
        }
        if let Some(period) = alarm.period {
            let period_nanos = u128::from(period.get());
            let remainder_nanos = (now_nanos - deadline_nanos) % period_nanos;
            alarm.deadline_nanos = now_nanos + (period_nanos - remainder_nanos);
        } else {
            *current = None;
        }
        Status::Ready(duration_from_nanos(deadline_nanos))
    }

    fn try_recv(&self) -> Option<Duration> {
        match self.poll(&self.clock.source()) {
            Status::Ready(timestamp) => Some(timestamp),
            Status::Wait(_) => None,
        }
    }

    fn recv(&self) -> Duration {
        self.recv_from(self.clock.source())
    }

    fn recv_from(&self, mut source: MutexGuard<'_, Source>) -> Duration {
        loop {
            match self.poll(&source) {
                Status::Ready(timestamp) => return timestamp,
                Status::Wait(Some(wait)) => {
                    (source, _) = self
                        .clock
                        .changed
                        .wait_timeout(source, wait)
                        .unwrap_or_else(PoisonError::into_inner);
                }
                Status::Wait(None) => {
                    source = self
                        .clock
                        .changed
                        .wait(source)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
        }
    }

    #[cfg(feature = "tokio")]
    async fn recv_async(&self) -> Duration {
        use std::future::{Future, poll_fn};
        use std::pin::pin;
        use std::task::Poll;

        loop {
            // notify_waiters reaches this future from creation, before its first poll.
            let changed = self.clock.notified.notified();
            let status = self.poll(&self.clock.source());
            match status {
                Status::Ready(timestamp) => return timestamp,
                Status::Wait(Some(wait)) => {
                    let mut changed = pin!(changed);
                    let mut sleep = pin!(tokio::time::sleep(wait));
                    poll_fn(|cx| {
                        if changed.as_mut().poll(cx).is_ready() {
                            Poll::Ready(())
                        } else {
                            sleep.as_mut().poll(cx)
                        }
                    })
                    .await;
                }
                Status::Wait(None) => changed.await,
            }
        }
    }
}

fn duration_from_nanos(nanos: u128) -> Duration {
    const NANOS_PER_SECOND: u128 = 1_000_000_000;
    // An elapsed timestamp cannot exceed Duration::MAX, and a wait always
    // fits in the positive Go duration range.
    let seconds = u64::try_from(nanos / NANOS_PER_SECOND).unwrap_or(u64::MAX);
    let subsec_nanos = u32::try_from(nanos % NANOS_PER_SECOND).unwrap_or_default();
    Duration::new(seconds, subsec_nanos)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    #[test]
    fn reset_wakes_a_blocked_receiver() -> Result<(), Box<dyn Error>> {
        let clock = ManualClock::new();
        let timer = Arc::new(Timer::with_clock(10, &clock));
        let receiver = Arc::clone(&timer);
        let (starting, started) = mpsc::channel();
        let (finished, result) = mpsc::channel();
        let handle = thread::spawn(move || {
            let source = receiver.0.clock.source();
            // Reset also needs this lock. It will acquire it once the
            // receiver has entered the condition-variable wait.
            if starting.send(()).is_ok() {
                let _ = finished.send(receiver.0.recv_from(source));
            }
        });
        let timeout = Duration::from_secs(2);
        started.recv_timeout(timeout)?;
        assert!(timer.reset(0));
        assert_eq!(result.recv_timeout(timeout)?, Duration::ZERO);
        assert!(handle.join().is_ok());
        Ok(())
    }
}
