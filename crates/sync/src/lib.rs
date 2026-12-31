//! Go-compatible synchronization primitives implemented with safe Rust.
//!
//! The crate provides [`WaitGroup`], [`Once`], and [`Cond`], with APIs that
//! preserve their Go synchronization behavior while representing misuse as
//! Rust errors where practical. `Cond` works with an identity-carrying
//! [`LockGuard`], so a wait always releases and reacquires the same lock.
//!
//! ```
//! use go_compat_sync::WaitGroup;
//! use std::thread;
//!
//! let group = WaitGroup::new();
//! let task = group.task()?;
//! let worker = thread::spawn(move || drop(task));
//! group.wait();
//! worker.join().map_err(|_| "worker panicked")?;
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

#[cfg(feature = "tokio")]
use std::collections::HashMap;
use std::collections::VecDeque;
use std::ops::{Deref, DerefMut};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
#[cfg(feature = "tokio")]
use tokio::sync::Notify;

/// A counter and wait mechanism corresponding to Go's `sync.WaitGroup`.
///
/// A zero counter makes [`WaitGroup::wait`] return immediately. A group may be
/// reused after all waiters have returned. Register work before starting it.
/// [`WaitGroup::task`] returns a guard that completes its own registration
/// on drop. Pair manual increments with [`WaitGroup::done`].
#[derive(Clone, Debug, Default)]
pub struct WaitGroup {
    inner: Arc<WaitGroupInner>,
}

#[derive(Debug, Default)]
struct WaitGroupInner {
    state: Mutex<WaitGroupState>,
    changed: Condvar,
}

#[derive(Debug, Default)]
struct WaitGroupState {
    count: usize,
    task_guards: usize,
    waiters: usize,
    #[cfg(feature = "tokio")]
    notifications: HashMap<usize, Arc<Notify>>,
}

impl WaitGroupInner {
    fn complete(&self, mut state: MutexGuard<'_, WaitGroupState>, amount: usize) {
        state.count -= amount;
        if state.count != 0 {
            return;
        }
        #[cfg(feature = "tokio")]
        let notifications = std::mem::take(&mut state.notifications);
        drop(state);
        self.changed.notify_all();
        #[cfg(feature = "tokio")]
        for notify in notifications.into_values() {
            // A task guard can be completing during unwinding. Keep
            // executor panics out of Drop and deliver every notification.
            use std::panic::{AssertUnwindSafe, catch_unwind};
            if let Err(payload) = catch_unwind(AssertUnwindSafe(|| notify.notify_one()))
                && let Err(second) = catch_unwind(AssertUnwindSafe(|| drop(payload)))
            {
                // A custom panic payload can itself panic on drop.
                std::mem::forget(second);
            }
        }
    }
}

// Each future owns its notification until it completes or is dropped.
// Even a notification already sent counts as a waiter until then.
#[cfg(feature = "tokio")]
struct AsyncWait<'a> {
    group: &'a WaitGroupInner,
    notify: Arc<Notify>,
}

#[cfg(feature = "tokio")]
impl AsyncWait<'_> {
    fn id(&self) -> usize {
        Arc::as_ptr(&self.notify).addr()
    }
}

#[cfg(feature = "tokio")]
impl Drop for AsyncWait<'_> {
    fn drop(&mut self) {
        let mut state = lock(&self.group.state);
        state.notifications.remove(&self.id());
        state.waiters -= 1;
    }
}

/// Errors returned when a wait group operation would violate its counter.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum WaitGroupError {
    /// A decrement would make the counter negative.
    NegativeCount,
    /// An increment would exceed Go's signed 32-bit wait group counter.
    CounterOverflow,
    /// A manual decrement would consume a count owned by a live task guard.
    TaskGuardOutstanding,
    /// A new positive count was added after the counter reached zero while
    /// waiters from the previous generation were still waking.
    AddWhileWaiting,
}

impl std::fmt::Display for WaitGroupError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let message = match self {
            Self::NegativeCount => "wait group counter would become negative",
            Self::CounterOverflow => "wait group counter overflow",
            Self::TaskGuardOutstanding => "wait group decrement would consume a task guard",
            Self::AddWhileWaiting => "wait group add while previous waiters are waking",
        };
        formatter.write_str(message)
    }
}

impl std::error::Error for WaitGroupError {}

impl WaitGroup {
    /// Creates an empty wait group.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Create a group with its first task already registered.
    ///
    /// This is useful when one owner releases multiple waiters. Dropping
    /// the returned [`Task`] completes the initial registration.
    #[must_use = "retain the task guard until the initial work completes"]
    pub fn with_task() -> (Self, Task) {
        let group = Self::new();
        let task = group
            .task()
            .unwrap_or_else(|_| unreachable!("new group is empty"));
        (group, task)
    }

    /// Adds `delta` to the counter, reporting Go-style counter misuse.
    ///
    /// Positive additions must happen before a wait observes the counter at
    /// zero. This method reports invalid operations as [`WaitGroupError`]
    /// instead of panicking.
    ///
    /// # Errors
    ///
    /// Returns [`WaitGroupError::NegativeCount`] if the resulting counter is
    /// negative, [`WaitGroupError::CounterOverflow`] above Go's signed 32-bit
    /// limit, [`WaitGroupError::AddWhileWaiting`] during a generation's final
    /// wakeup, or [`WaitGroupError::TaskGuardOutstanding`] when a manual
    /// decrement would consume a count owned by a live task guard.
    pub fn add(&self, delta: isize) -> Result<(), WaitGroupError> {
        let mut state = lock(&self.inner.state);
        if delta < 0 {
            let amount = delta.unsigned_abs();
            if amount > state.count {
                return Err(WaitGroupError::NegativeCount);
            }
            if amount > state.count - state.task_guards {
                return Err(WaitGroupError::TaskGuardOutstanding);
            }
            self.inner.complete(state, amount);
            return Ok(());
        }
        let amount = usize::try_from(delta).map_err(|_| WaitGroupError::CounterOverflow)?;
        add_count(&mut state, amount)
    }

    /// Decrements the counter by one.
    ///
    /// # Errors
    ///
    /// Returns [`WaitGroupError::NegativeCount`] when the counter is zero or
    /// [`WaitGroupError::TaskGuardOutstanding`] when a live task guard owns the
    /// only outstanding count.
    pub fn done(&self) -> Result<(), WaitGroupError> {
        self.add(-1)
    }

    /// Waits until the counter reaches zero.
    pub fn wait(&self) {
        let mut state = lock(&self.inner.state);
        if state.count == 0 {
            return;
        }
        state.waiters += 1;
        while state.count != 0 {
            state = wait(&self.inner.changed, state);
        }
        state.waiters -= 1;
    }

    /// Wait asynchronously until the counter reaches zero.
    ///
    /// This registers on first poll. Dropping the future withdraws its
    /// wait without changing the work count. Before starting a new
    /// generation, finish or drop every wait for the preceding one.
    #[cfg(feature = "tokio")]
    pub async fn wait_async(&self) {
        let waiter = {
            let mut state = lock(&self.inner.state);
            if state.count == 0 {
                return;
            }
            let waiter = AsyncWait {
                group: &self.inner,
                notify: Arc::new(Notify::new()),
            };
            state.waiters += 1;
            state
                .notifications
                .insert(waiter.id(), Arc::clone(&waiter.notify));
            waiter
        };
        // A completion between registration and the first poll leaves
        // a permit on this waiter's private notifier.
        waiter.notify.notified().await;
    }

    /// Registers one task and returns a guard that completes it on drop.
    ///
    /// # Errors
    ///
    /// Returns [`WaitGroupError::AddWhileWaiting`] if the prior generation is
    /// still waking, or [`WaitGroupError::CounterOverflow`] at the counter
    /// limit.
    pub fn task(&self) -> Result<Task, WaitGroupError> {
        let mut state = lock(&self.inner.state);
        add_count(&mut state, 1)?;
        state.task_guards += 1;
        drop(state);
        Ok(Task {
            group: Arc::clone(&self.inner),
        })
    }
}

/// A registered unit of work that decrements its wait group when dropped.
///
/// Use this guard to complete work registered with [`WaitGroup::task`]. Do not
/// manually decrement a count owned by a live task guard. The wait group
/// rejects that operation so a later guard drop cannot consume a new task's
/// count.
#[must_use = "dropping the task guard marks its work complete"]
#[derive(Debug)]
pub struct Task {
    group: Arc<WaitGroupInner>,
}

impl Drop for Task {
    fn drop(&mut self) {
        let mut state = lock(&self.group.state);
        // Only a guard can decrement a registration made by task().
        state.task_guards -= 1;
        self.group.complete(state, 1);
    }
}

fn add_count(state: &mut WaitGroupState, amount: usize) -> Result<(), WaitGroupError> {
    if amount > 0 && state.count == 0 && state.waiters != 0 {
        return Err(WaitGroupError::AddWhileWaiting);
    }
    let new_count = state
        .count
        .checked_add(amount)
        .ok_or(WaitGroupError::CounterOverflow)?;
    if new_count > i32::MAX as usize {
        return Err(WaitGroupError::CounterOverflow);
    }
    state.count = new_count;
    Ok(())
}

/// A one-time initializer corresponding to Go's `sync.Once`.
///
/// The first caller runs the closure. Other callers wait for it to finish.
/// Completion is published during unwinding too. If the closure panics,
/// the panic escapes from the first caller. Later callers return without
/// running their closure, as in Go.
#[derive(Debug, Default)]
pub struct Once {
    state: Mutex<OnceState>,
    changed: Condvar,
}

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
enum OnceState {
    #[default]
    Empty,
    Running,
    Complete,
}

impl Once {
    /// Creates an uninitialized once value.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Runs `function` once and waits for an in-progress call to finish.
    pub fn call_once<F>(&self, function: F)
    where
        F: FnOnce(),
    {
        let mut state = lock(&self.state);
        loop {
            match *state {
                OnceState::Complete => return,
                OnceState::Running => state = wait(&self.changed, state),
                OnceState::Empty => {
                    *state = OnceState::Running;
                    drop(state);
                    let _completion = OnceCompletion { once: self };
                    function();
                    return;
                }
            }
        }
    }
}

struct OnceCompletion<'a> {
    once: &'a Once,
}

impl Drop for OnceCompletion<'_> {
    fn drop(&mut self) {
        *lock(&self.once.state) = OnceState::Complete;
        self.once.changed.notify_all();
    }
}

/// A poison-tolerant mutex whose guard can be passed safely to [`Cond::wait`].
///
/// `Lock` records its identity inside each [`LockGuard`], so a condition wait
/// always releases and reacquires the same lock.
#[derive(Debug)]
pub struct Lock<T> {
    inner: Mutex<T>,
}

impl<T> Lock<T> {
    /// Creates a lock containing `value`.
    #[must_use]
    pub fn new(value: T) -> Self {
        Self {
            inner: Mutex::new(value),
        }
    }

    /// Acquires this lock, recovering its value if a prior holder panicked.
    pub fn lock(&self) -> LockGuard<'_, T> {
        LockGuard {
            lock: self,
            guard: lock(&self.inner),
        }
    }
}

/// A guard that retains the identity of the [`Lock`] it protects.
#[derive(Debug)]
pub struct LockGuard<'a, T> {
    lock: &'a Lock<T>,
    guard: MutexGuard<'a, T>,
}

impl<T> Deref for LockGuard<'_, T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        &self.guard
    }
}

impl<T> DerefMut for LockGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.guard
    }
}

/// A condition variable corresponding to Go's `sync.Cond`.
///
/// `wait` accepts and returns a Rust [`LockGuard`]. It atomically registers
/// the waiter before releasing the supplied lock, then reacquires that lock
/// before returning. Unlike a raw operating-system condition variable, this
/// API filters spurious wakeups. As in Go, a signal sent before a waiter has
/// registered is not saved for a future waiter.
#[derive(Debug, Default)]
pub struct Cond {
    waiting: Mutex<VecDeque<Arc<WaitTicket>>>,
}

#[derive(Debug, Default)]
struct WaitTicket {
    granted: Mutex<bool>,
    changed: Condvar,
}

impl WaitTicket {
    fn wake(&self) {
        *lock(&self.granted) = true;
        self.changed.notify_one();
    }
}

impl Cond {
    /// Creates a condition variable with no waiters.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Atomically releases `guard`, blocks until signaled, then reacquires its lock.
    pub fn wait<'a, T>(&self, guard: LockGuard<'a, T>) -> LockGuard<'a, T> {
        let LockGuard { lock: mutex, guard } = guard;
        let ticket = Arc::new(WaitTicket::default());
        lock(&self.waiting).push_back(Arc::clone(&ticket));
        drop(guard);
        let mut granted = lock(&ticket.granted);
        while !*granted {
            granted = wait(&ticket.changed, granted);
        }
        drop(granted);
        mutex.lock()
    }

    /// Wakes one waiter that has already registered, if any.
    pub fn signal(&self) {
        let ticket = lock(&self.waiting).pop_front();
        if let Some(ticket) = ticket {
            ticket.wake();
        }
    }

    /// Wakes every waiter that has already registered.
    pub fn broadcast(&self) {
        let tickets = std::mem::take(&mut *lock(&self.waiting));
        for ticket in tickets {
            ticket.wake();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn wait<'a, T>(condition: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    condition
        .wait(guard)
        .unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signal_grants_one_existing_ticket_then_broadcast_grants_the_rest() {
        let condition = Cond::new();
        let tickets: Vec<_> = (0..3).map(|_| Arc::new(WaitTicket::default())).collect();
        condition.signal();
        lock(&condition.waiting).extend(tickets.iter().cloned());
        let granted = || tickets.iter().filter(|t| *lock(&t.granted)).count();
        assert_eq!(granted(), 0);
        condition.signal();
        assert_eq!(granted(), 1);
        assert_eq!(lock(&condition.waiting).len(), 2);
        condition.broadcast();
        assert_eq!(granted(), 3);
        assert!(lock(&condition.waiting).is_empty());
    }

    #[test]
    fn a_generation_cannot_restart_during_the_final_wakeup() {
        let group = WaitGroup::new();
        lock(&group.inner.state).waiters = 1;
        assert_eq!(group.add(0), Ok(()));
        assert_eq!(group.add(1), Err(WaitGroupError::AddWhileWaiting));
        assert!(matches!(group.task(), Err(WaitGroupError::AddWhileWaiting)));
        assert_eq!(lock(&group.inner.state).count, 0);
    }
}
