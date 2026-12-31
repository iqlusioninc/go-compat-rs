use std::collections::BTreeMap;
use std::io;
use std::sync::{Arc, Condvar, Mutex, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

use crate::state::{Signal, Tree, id};
use crate::{Cancellation, lock, suppress_unwind};

static QUEUE: Mutex<Option<Arc<DeadlineQueue>>> = Mutex::new(None);

// Bound the interval passed to the operating system for distant deadlines.
const MAX_WAIT: Duration = Duration::from_secs(60 * 60);

pub(super) fn queue() -> io::Result<Arc<DeadlineQueue>> {
    let mut slot = lock(&QUEUE);
    if let Some(queue) = slot.as_ref() {
        return Ok(Arc::clone(queue));
    }
    let queue = Arc::new(DeadlineQueue::default());
    let worker = Arc::clone(&queue);
    thread::Builder::new()
        .name("go-compat-context".into())
        .spawn(move || worker.run())?;
    *slot = Some(Arc::clone(&queue));
    Ok(queue)
}

#[derive(Default)]
pub(super) struct DeadlineQueue {
    timers: Mutex<BTreeMap<Key, Entry>>,
    changed: Condvar,
}

#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
struct Key {
    deadline: Instant,
    signal_id: usize,
}

struct Entry {
    tree: Weak<Tree>,
    signal: Weak<Signal>,
    cancellation: Cancellation,
}

pub(super) struct Timer {
    queue: Arc<DeadlineQueue>,
    deadline: Instant,
    signal: Weak<Signal>,
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.queue.remove(Key {
            deadline: self.deadline,
            signal_id: self.signal.as_ptr().addr(),
        });
    }
}

impl DeadlineQueue {
    pub(super) fn insert(
        self: &Arc<Self>,
        deadline: Instant,
        tree: &Arc<Tree>,
        signal: &Arc<Signal>,
        cancellation: Cancellation,
    ) -> Timer {
        let key = Key {
            deadline,
            signal_id: id(signal),
        };
        let entry = Entry {
            tree: Arc::downgrade(tree),
            signal: Arc::downgrade(signal),
            cancellation,
        };
        {
            let mut timers = lock(&self.timers);
            let earlier = timers
                .first_key_value()
                .is_none_or(|(first, _)| key < *first);
            timers.insert(key, entry);
            if earlier {
                self.changed.notify_one();
            }
        }
        Timer {
            queue: Arc::clone(self),
            deadline,
            signal: Arc::downgrade(signal),
        }
    }

    fn remove(&self, key: Key) {
        let removed = {
            let mut timers = lock(&self.timers);
            let first = timers
                .first_key_value()
                .is_some_and(|(first, _)| key == *first);
            let removed = timers.remove(&key);
            if first {
                self.changed.notify_one();
            }
            removed
        };
        suppress_unwind(move || drop(removed));
    }

    fn next(&self) -> Entry {
        let mut timers = lock(&self.timers);
        loop {
            if let Some((&key, _)) = timers.first_key_value() {
                let remaining = key.deadline.saturating_duration_since(Instant::now());
                if remaining.is_zero() {
                    if let Some((_, entry)) = timers.pop_first() {
                        return entry;
                    }
                } else {
                    let (guard, _) = self
                        .changed
                        .wait_timeout(timers, remaining.min(MAX_WAIT))
                        .unwrap_or_else(PoisonError::into_inner);
                    timers = guard;
                }
            } else {
                timers = self
                    .changed
                    .wait(timers)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    fn run(&self) {
        loop {
            let entry = self.next();
            suppress_unwind(move || {
                let entry = entry;
                if let (Some(tree), Some(signal)) = (entry.tree.upgrade(), entry.signal.upgrade()) {
                    tree.cancel(&signal, &entry.cancellation);
                }
            });
        }
    }
}
