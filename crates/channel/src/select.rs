//! The committing side always holds every distinct channel gate in this
//! select, in a single global order. Only after checking every case can
//! it park. In particular, two opposite cases of one unbuffered select
//! can never match one another.

use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::queue::{Direction, Status, Ticket, Transfer};
use super::{Channel, SendError, lock};

#[derive(Clone, Copy)]
pub(crate) struct Winner {
    pub(crate) index: usize,
    pub(crate) status: Status,
}

#[derive(Default, Clone, Copy)]
enum Decision {
    #[default]
    Waiting,
    Won(Winner),
    Cancelled,
}

// One decision per select, shared by all its waiting cases. The winner
// moves the value under this same mutex before publishing completion.
#[derive(Default)]
pub(crate) struct Choice {
    decision: Mutex<Decision>,
    changed: Condvar,
    #[cfg(feature = "tokio")]
    notify: tokio::sync::Notify,
}

impl Choice {
    pub(crate) fn claim(&self, winner: Winner, transfer: impl FnOnce()) -> bool {
        let mut state = lock(&self.decision);
        if matches!(*state, Decision::Waiting) {
            transfer();
            *state = Decision::Won(winner);
            true
        } else {
            false
        }
    }

    pub(crate) fn wake(&self) {
        self.changed.notify_one();
        #[cfg(feature = "tokio")]
        self.notify.notify_one();
    }

    // A broken executor waker must not strand other channel waiters.
    // As with a single transfer, propagate a panic to the caller after
    // publishing all results. No channel locks are held here.
    pub(crate) fn wake_all(peers: &[Arc<Self>]) {
        for peer in peers {
            peer.changed.notify_one();
        }
        #[cfg(feature = "tokio")]
        {
            use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
            let mut failed = None;
            for peer in peers {
                if let Err(payload) = catch_unwind(AssertUnwindSafe(|| peer.notify.notify_one())) {
                    if failed.is_none() {
                        failed = Some(payload);
                    } else if let Err(nested) = catch_unwind(AssertUnwindSafe(|| drop(payload))) {
                        // Even a custom panic payload can panic on drop.
                        // Do not unwind through the remaining notifications.
                        std::mem::forget(nested);
                    }
                }
            }
            if let Some(payload) = failed {
                resume_unwind(payload);
            }
        }
    }

    fn cancel(&self) -> Option<Winner> {
        let mut state = lock(&self.decision);
        if let Decision::Won(winner) = *state {
            Some(winner)
        } else {
            *state = Decision::Cancelled;
            None
        }
    }

    fn wait(&self) -> Winner {
        let state = self
            .changed
            .wait_while(lock(&self.decision), |v| matches!(v, Decision::Waiting))
            .unwrap_or_else(PoisonError::into_inner);
        match *state {
            Decision::Won(winner) => winner,
            _ => unreachable!("only the waiting owner can cancel"),
        }
    }

    fn wait_timeout(&self, duration: Duration) -> Option<Winner> {
        let (mut state, _) = self
            .changed
            .wait_timeout_while(lock(&self.decision), duration, |v| {
                matches!(v, Decision::Waiting)
            })
            .unwrap_or_else(PoisonError::into_inner);
        if let Decision::Won(winner) = *state {
            Some(winner)
        } else {
            *state = Decision::Cancelled;
            None
        }
    }
}

// Erase only the operation. The payload stays in a typed slot and can
// itself borrow data. No user closure runs until all gates are released.
trait Case<R>: Send {
    fn gate(&self) -> Option<&Mutex<()>>;
    fn probe(&self) -> Option<Transfer>;
    fn register(&self, choice: &Arc<Choice>, index: usize) -> Option<Ticket>;
    fn unlink(&self, ticket: Ticket);
    fn finish(self: Box<Self>, status: Status) -> R;
}

struct Arm<'a, T, F> {
    channel: &'a Channel<T>,
    direction: Direction,
    slot: Arc<Mutex<Option<T>>>,
    callback: F,
}

impl<T: Send, F: FnOnce(Status, Option<T>) -> R + Send, R> Case<R> for Arm<'_, T, F> {
    fn gate(&self) -> Option<&Mutex<()>> {
        self.channel.inner.as_ref().map(|c| &c.gate)
    }

    fn probe(&self) -> Option<Transfer> {
        let channel = self.channel.inner.as_ref()?;
        // No peer has access to this slot until register().
        channel.transfer_locked(self.direction, &mut *lock(&self.slot))
    }

    fn register(&self, choice: &Arc<Choice>, index: usize) -> Option<Ticket> {
        let channel = self.channel.inner.as_ref()?;
        Some(channel.register_locked(self.direction, choice, index, &self.slot))
    }

    fn unlink(&self, ticket: Ticket) {
        if let Some(channel) = &self.channel.inner {
            channel.unlink(self.direction, ticket);
        }
    }

    fn finish(self: Box<Self>, status: Status) -> R {
        let value = lock(&self.slot).take();
        (self.callback)(status, value)
    }
}

/// A Go-style selection. Cases can use different payload types, and their
/// callbacks must all return the same type `R`. A closed send counts as
/// ready and passes the value back as [`SendError`]. Nil cases never win.
///
/// Send operands are evaluated once, when building the cases. A random
/// permutation gives each ready case an equal chance, including repeated
/// cases on the same channel. Only the winning callback runs, on the caller.
/// Unselected send values are dropped when the selection ends.
///
/// ```
/// use go_compat_channel::{Channel, Select};
///
/// let input = Channel::<String>::nil();
/// let output = Channel::new(1);
/// let result = Select::new()
///     .recv(&input, |_| false)
///     .send(&output, 17, |sent| sent.is_ok())
///     .try_wait();
/// assert_eq!(result, Some(true));
/// assert_eq!(output.recv(), Some(17));
/// ```
#[must_use = "a selection does nothing until started"]
pub struct Select<'a, R> {
    cases: Vec<Box<dyn Case<R> + 'a>>,
}

impl<R> Default for Select<'_, R> {
    fn default() -> Self {
        Self { cases: Vec::new() }
    }
}

impl<'a, R> Select<'a, R> {
    /// Create a selection with no cases. Waiting with no enabled cases
    /// blocks indefinitely unless a timeout or default is supplied.
    pub fn new() -> Self {
        Self::default()
    }

    /// Add a receive. The callback receives `None` on a drained closed channel.
    pub fn recv<T: Send + 'a>(
        mut self,
        channel: &'a Channel<T>,
        receive: impl FnOnce(Option<T>) -> R + Send + 'a,
    ) -> Self {
        self.cases.push(Box::new(Arm {
            channel,
            direction: Direction::Receive,
            slot: Arc::default(),
            callback: move |_, value| receive(value),
        }));
        self
    }

    /// Add a send. The callback receives the unsent value on close.
    pub fn send<T: Send + 'a>(
        mut self,
        channel: &'a Channel<T>,
        value: T,
        send: impl FnOnce(Result<(), SendError<T>>) -> R + Send + 'a,
    ) -> Self {
        self.cases.push(Box::new(Arm {
            channel,
            direction: Direction::Send,
            slot: Arc::new(Mutex::new(Some(value))),
            callback: move |status, value| {
                send(match (status, value) {
                    (Status::Transferred, None) => Ok(()),
                    (Status::Closed, Some(v)) => Err(SendError(v)),
                    _ => unreachable!("only a successful send consumes the value"),
                })
            },
        }));
        self
    }

    /// Commit exactly one case, or return `None` like a `default` branch.
    #[must_use]
    pub fn try_wait(self) -> Option<R> {
        self.begin(false).cancel()
    }

    /// Block the calling thread until one case commits.
    #[must_use]
    pub fn wait(self) -> R {
        self.start().wait()
    }

    /// Try ready cases, then park for the remaining part of `duration`.
    /// Lock contention, cleanup and callbacks can extend the call.
    /// If this returns `None` no case committed.
    #[must_use]
    pub fn wait_timeout(self, duration: Duration) -> Option<R> {
        if duration.is_zero() {
            self.try_wait()
        } else {
            let started = Instant::now();
            self.start()
                .wait_timeout(duration.saturating_sub(started.elapsed()))
        }
    }

    /// Commit immediately or register all cases before returning. Callbacks
    /// run when collecting the result from the [`Pending`] handle.
    pub fn start(self) -> Pending<'a, R> {
        self.begin(true)
    }

    /// Wait on Tokio without parking a thread. Dropping this future can
    /// discard an already committed result. Use [`Self::start`] and
    /// [`Pending::ready`] when cancellation must preserve the result.
    #[cfg(feature = "tokio")]
    pub async fn wait_async(self) -> R {
        let mut pending = self.start();
        pending.ready().await;
        pending.wait()
    }

    fn begin(self, park: bool) -> Pending<'a, R> {
        let mut pending = Pending {
            select: self,
            choice: Arc::default(),
            registrations: Vec::new(),
        };
        let cases = &pending.select.cases;
        let mut order: Vec<_> = (0..cases.len()).collect();
        fastrand::shuffle(&mut order);
        let mut gates: Vec<_> = cases.iter().filter_map(|arm| arm.gate()).collect();
        gates.sort_unstable_by_key(|gate| std::ptr::from_ref(*gate));
        gates.dedup_by(|a, b| std::ptr::eq(*a, *b));
        let guards: Vec<_> = gates.into_iter().map(lock).collect();
        let mut wake = None;
        let selected = order.iter().any(|&index| {
            if let Some(transfer) = cases[index].probe() {
                let winner = Winner {
                    index,
                    status: transfer.status,
                };
                pending.choice.claim(winner, || {});
                wake = transfer.wake;
                true
            } else {
                false
            }
        });
        if !selected && park {
            for index in order {
                if let Some(ticket) = cases[index].register(&pending.choice, index) {
                    pending.registrations.push((index, ticket));
                }
            }
        }
        drop(guards);
        if let Some(peer) = wake {
            peer.wake();
        }
        pending
    }
}

/// A selection that has committed or is waiting to commit.
///
/// A peer can complete a rendezvous while this handle is unpolled. Dropping
/// the handle removes all registrations, but discards an already committed
/// result. To preserve the result when cancellation races a peer, keep the
/// handle and call [`cancel`](Self::cancel), which checks and withdraws
/// atomically. No callback runs from `Drop`.
#[must_use = "dropping a pending selection discards its result"]
pub struct Pending<'a, R> {
    select: Select<'a, R>,
    choice: Arc<Choice>,
    registrations: Vec<(usize, Ticket)>,
}

impl<R> Pending<'_, R> {
    /// Has a case already committed? Once ready, this handle stays ready
    /// until the result is collected. No callback runs during this check.
    #[must_use]
    pub fn is_ready(&self) -> bool {
        matches!(*lock(&self.choice.decision), Decision::Won(_))
    }

    /// Wait for a ready operation and run its callback.
    #[must_use]
    pub fn wait(self) -> R {
        let winner = self.choice.wait();
        self.finish(winner)
    }

    /// Take a committed result or withdraw the selection. If this returns
    /// `None` no operation committed and no peer can commit one later.
    #[must_use]
    pub fn cancel(self) -> Option<R> {
        self.choice.cancel().map(|winner| self.finish(winner))
    }

    /// Suspend until one case commits. Cancelling the readiness wait leaves
    /// this handle and its registrations intact. Call [`Self::wait`] for the
    /// result, or [`Self::cancel`] to resolve a race with another event.
    #[cfg(feature = "tokio")]
    pub async fn ready(&mut self) {
        // There is just one waiter, so notify_one retains a permit even if
        // the peer commits before notified() has first been polled.
        while !self.is_ready() {
            self.choice.notify.notified().await;
        }
    }

    fn wait_timeout(self, duration: Duration) -> Option<R> {
        self.choice
            .wait_timeout(duration)
            .map(|winner| self.finish(winner))
    }

    fn finish(mut self, winner: Winner) -> R {
        self.unlink();
        let case = self.select.cases.swap_remove(winner.index);
        drop(self);
        case.finish(winner.status)
    }

    fn unlink(&mut self) {
        for (index, ticket) in self.registrations.drain(..) {
            self.select.cases[index].unlink(ticket);
        }
    }
}

impl<R> Drop for Pending<'_, R> {
    fn drop(&mut self) {
        if !self.registrations.is_empty() {
            self.choice.cancel();
            self.unlink();
        }
    }
}
