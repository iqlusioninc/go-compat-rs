use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::Instant;

#[cfg(feature = "channel")]
use go_compat_channel::Channel;
#[cfg(feature = "tokio")]
use go_compat_sync::{Task, WaitGroup};
#[cfg(feature = "channel")]
use std::{convert::Infallible, sync::OnceLock};

use crate::timer::{DeadlineQueue, Timer};
use crate::{Cancellation, Cause, Error, lock};

#[derive(Default)]
pub(super) struct Signal {
    state: Mutex<SignalState>,
    ready: Condvar,
    #[cfg(feature = "channel")]
    channel: OnceLock<Channel<Infallible>>,
}

#[derive(Default)]
struct SignalState {
    cancellation: Option<Cancellation>,
    #[cfg(feature = "tokio")]
    async_waiters: Option<(WaitGroup, Task)>,
}

impl Signal {
    fn cancellation(&self) -> Option<Cancellation> {
        lock(&self.state).cancellation.clone()
    }

    // The tree uses these raw checks under its lock. Public observers
    // must finish a pending channel close outside all context locks.
    fn is_canceled(&self) -> bool {
        lock(&self.state).cancellation.is_some()
    }

    fn observed(&self) -> Option<Cancellation> {
        let event = self.cancellation()?;
        // Go's cancelCtx.Err waits for Done to close. If publication
        // raced notification, help close here so a later data transfer
        // cannot beat an already observed cancellation on a parked select.
        #[cfg(feature = "channel")]
        self.close_channel();
        Some(event)
    }

    pub(super) fn err(&self) -> Option<Error> {
        self.observed().map(|event| event.error)
    }

    pub(super) fn cause(&self) -> Option<Cause> {
        self.observed().map(|event| event.cause)
    }

    fn status_after_wake(&self) -> Error {
        self.err()
            .unwrap_or_else(|| unreachable!("cancellation published before wake"))
    }

    pub(super) fn wait(&self) -> Error {
        let guard = self
            .ready
            .wait_while(lock(&self.state), |state| state.cancellation.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        drop(guard);
        self.status_after_wake()
    }

    #[cfg(feature = "tokio")]
    pub(super) async fn wait_async(&self) -> Error {
        let waiting = {
            let mut state = lock(&self.state);
            if state.cancellation.is_some() {
                None
            } else {
                let (group, _) = state.async_waiters.get_or_insert_with(WaitGroup::with_task);
                Some(group.clone())
            }
        };
        if let Some(waiting) = waiting {
            waiting.wait_async().await;
        }
        self.status_after_wake()
    }

    #[cfg(feature = "channel")]
    pub(super) fn done_channel(&self) -> &Channel<Infallible> {
        // Install before checking the status. If cancellation already
        // scanned the channel slot we close it here. Otherwise the
        // canceling thread will see it. Closing twice is harmless.
        let channel = self.channel.get_or_init(|| Channel::new(0));
        if self.is_canceled() {
            self.close_channel();
        }
        channel
    }

    #[cfg(feature = "channel")]
    fn close_channel(&self) {
        if let Some(channel) = self.channel.get() {
            // A select may have an executor waker, just like wait_async.
            crate::suppress_unwind(|| {
                let _ = channel.close();
            });
        }
    }

    fn publish(&self, cancellation: Cancellation) {
        lock(&self.state).cancellation = Some(cancellation);
    }

    #[cfg(feature = "tokio")]
    fn wake_async(&self) {
        // Drop the task outside the signal lock. WaitGroup unregisters
        // canceled waits and isolates each executor waker independently.
        let waiting = lock(&self.state).async_waiters.take();
        drop(waiting);
    }
}

pub(super) enum DeadlineAction {
    None,
    Elapsed(Cancellation),
    Scheduled {
        deadline: Instant,
        cancellation: Cancellation,
        queue: Arc<DeadlineQueue>,
    },
}

pub(super) struct Registration {
    tree: Arc<Tree>,
    pub(super) signal: Arc<Signal>,
    pub(super) deadline: Option<Instant>,
}

impl Registration {
    pub(super) fn child(
        parent: Option<&Self>,
        deadline: Option<Instant>,
        action: &DeadlineAction,
    ) -> Arc<Self> {
        let tree = parent.map_or_else(
            || Arc::new(Tree::default()),
            |parent| Arc::clone(&parent.tree),
        );
        let signal = Arc::new(Signal::default());
        tree.insert(parent.map(|entry| id(&entry.signal)), &signal, action);
        Arc::new(Self {
            tree,
            signal,
            deadline,
        })
    }

    pub(super) fn cancel(&self, cancellation: &Cancellation) {
        self.tree.cancel(&self.signal, cancellation);
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        self.tree.release(id(&self.signal));
    }
}

// Tree entries and pending timers retain the signal's allocation, so its
// address cannot be reused while an operation still refers to the entry.
type Id = usize;

pub(super) fn id(signal: &Arc<Signal>) -> Id {
    Arc::as_ptr(signal).addr()
}

#[derive(Default)]
pub(super) struct Tree {
    state: Mutex<TreeState>,
}

#[derive(Default)]
struct TreeState {
    nodes: HashMap<Id, Node>,
}

struct Node {
    signal: Arc<Signal>,
    parent: Option<Id>,
    children: HashSet<Id>,
    owned: bool,
    timer: Option<Timer>,
}

impl Tree {
    fn insert(self: &Arc<Self>, parent: Option<Id>, signal: &Arc<Signal>, action: &DeadlineAction) {
        let mut state = lock(&self.state);
        let mut node = Node {
            signal: Arc::clone(signal),
            parent: None,
            children: HashSet::new(),
            owned: true,
            timer: None,
        };
        let ancestor = parent.and_then(|parent| state.nodes.get_mut(&parent));
        let inherited = ancestor
            .as_ref()
            .and_then(|ancestor| ancestor.signal.cancellation());
        if let Some(event) = inherited {
            signal.publish(event);
        } else {
            match action {
                DeadlineAction::None => {}
                DeadlineAction::Elapsed(event) => signal.publish(event.clone()),
                DeadlineAction::Scheduled {
                    deadline,
                    cancellation,
                    queue,
                } => {
                    if *deadline <= Instant::now() {
                        signal.publish(cancellation.clone());
                    } else {
                        node.timer =
                            Some(queue.insert(*deadline, self, signal, cancellation.clone()));
                    }
                }
            }
            if let Some(ancestor) = ancestor.filter(|_| !signal.is_canceled()) {
                ancestor.children.insert(id(signal));
                node.parent = parent;
            }
        }
        state.nodes.insert(id(signal), node);
    }

    pub(super) fn cancel(&self, signal: &Arc<Signal>, cancellation: &Cancellation) {
        let target = id(signal);
        let (affected, unowned) = {
            let mut state = lock(&self.state);
            let Some(first) = state.nodes.get_mut(&target) else {
                return;
            };
            if first.signal.is_canceled() {
                return;
            }

            let parent = first.parent.take();
            state.unlink(parent, target);
            let mut unowned = state.prune(parent);
            let mut pending = vec![target];
            let mut affected = Vec::new();
            while let Some(id) = pending.pop() {
                if let Some(mut node) = state.nodes.remove(&id) {
                    pending.extend(std::mem::take(&mut node.children));
                    node.signal.publish(cancellation.clone());
                    affected.push((Arc::clone(&node.signal), node.timer.take()));
                    if node.owned {
                        node.parent = None;
                        state.nodes.insert(id, node);
                    } else {
                        unowned.push(node);
                    }
                }
            }
            (affected, unowned)
        };

        // Release every blocking waiter before invoking an executor's
        // waker or dropping a timer's user-supplied cause.
        for (signal, _) in &affected {
            signal.ready.notify_all();
        }
        #[cfg(feature = "channel")]
        for (signal, _) in &affected {
            signal.close_channel();
        }
        #[cfg(feature = "tokio")]
        for (signal, _) in &affected {
            signal.wake_async();
        }
        drop(affected);
        drop(unowned);
    }

    fn release(&self, id: Id) {
        let removed = {
            let mut state = lock(&self.state);
            if let Some(node) = state.nodes.get_mut(&id) {
                node.owned = false;
            }
            state.prune(Some(id))
        };
        drop(removed);
    }
}

impl TreeState {
    fn unlink(&mut self, parent: Option<Id>, child: Id) {
        if let Some(ancestor) = parent.and_then(|id| self.nodes.get_mut(&id)) {
            ancestor.children.remove(&child);
        }
    }

    fn prune(&mut self, mut next: Option<Id>) -> Vec<Node> {
        let mut removed = Vec::new();
        while let Some(id) = next {
            if self
                .nodes
                .get(&id)
                .is_none_or(|node| node.owned || !node.children.is_empty())
            {
                break;
            }
            let Some(node) = self.nodes.remove(&id) else {
                break;
            };
            next = node.parent;
            self.unlink(next, id);
            removed.push(node);
        }
        removed
    }
}

#[cfg(test)]
mod tests;
