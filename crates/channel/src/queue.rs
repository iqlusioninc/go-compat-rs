//! Queue operations take shared locks in a fixed order. Channel gates
//! (in address order) precede the typed queue, then the waiting choice
//! and finally its shared slot. A probing case still has a private slot.
//! A selection releases its own lock before touching any channel. The
//! separate gate lets a single select lock channels of unrelated types
//! without erasing the values or requiring them to be 'static.

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Arc, Mutex};

use super::CloseError;
use super::lock;
use super::select::{Choice, Winner};

#[derive(Clone, Copy)]
pub(crate) enum Direction {
    Send,
    Receive,
}

#[derive(Clone, Copy)]
pub(crate) enum Status {
    Transferred,
    Closed,
}

pub(crate) struct Transfer {
    pub(crate) status: Status,
    // Never invoke the executor's waker or a callback under a channel lock.
    pub(crate) wake: Option<Arc<Choice>>,
}

struct Waiter<T> {
    choice: Arc<Choice>,
    index: usize,
    slot: Arc<Mutex<Option<T>>>,
}

// Every registration on a channel gets a fresh ticket, including multiple
// cases of the same selection. A delayed cleanup cannot unlink a new case.
// A 128-bit counter outlasts even one registration per nanosecond for
// the full range of a std::time::Duration.
pub(crate) type Ticket = u128;
type Waiters<T> = BTreeMap<Ticket, Waiter<T>>;

struct Queue<T> {
    next_ticket: Ticket,
    closed: bool,
    values: VecDeque<T>,
    senders: Waiters<T>,
    receivers: Waiters<T>,
}

// A waiting case might have lost a race on another channel or been
// cancelled. Only the winner can transfer its value, in either direction.
fn handoff<T>(queue: &mut Waiters<T>, slot: &mut Option<T>) -> Option<Arc<Choice>> {
    while let Some((_, waiter)) = queue.pop_first() {
        let winner = Winner {
            index: waiter.index,
            status: Status::Transferred,
        };
        if waiter.choice.claim(winner, || {
            std::mem::swap(slot, &mut *lock(&waiter.slot));
        }) {
            return Some(waiter.choice);
        }
    }
    None
}

impl<T> Queue<T> {
    fn waiters(&mut self, direction: Direction) -> &mut Waiters<T> {
        match direction {
            Direction::Send => &mut self.senders,
            Direction::Receive => &mut self.receivers,
        }
    }

    fn send(&mut self, capacity: usize, slot: &mut Option<T>) -> Option<Transfer> {
        if self.closed {
            return Some(Transfer {
                status: Status::Closed,
                wake: None,
            });
        }
        let wake = handoff(&mut self.receivers, slot);
        if wake.is_none() {
            if self.values.len() == capacity {
                return None;
            }
            self.values.push_back(slot.take()?);
        }
        Some(Transfer {
            status: Status::Transferred,
            wake,
        })
    }

    fn receive(&mut self, slot: &mut Option<T>) -> Option<Transfer> {
        if let Some(front) = self.values.pop_front() {
            *slot = Some(front);
            // Fill the vacated slot before unlocking so a newer sender
            // cannot pass an older blocked sender.
            let mut back = None;
            let wake = handoff(&mut self.senders, &mut back);
            if let Some(value) = back {
                self.values.push_back(value);
            }
            Some(Transfer {
                status: Status::Transferred,
                wake,
            })
        } else if self.closed {
            Some(Transfer {
                status: Status::Closed,
                wake: None,
            })
        } else {
            let peer = handoff(&mut self.senders, slot)?;
            Some(Transfer {
                status: Status::Transferred,
                wake: Some(peer),
            })
        }
    }
}

pub(crate) struct ChannelState<T> {
    pub(crate) capacity: usize,
    pub(crate) gate: Mutex<()>,
    queue: Mutex<Queue<T>>,
}

impl<T> ChannelState<T> {
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            gate: Mutex::new(()),
            queue: Mutex::new(Queue {
                closed: false,
                values: VecDeque::new(),
                next_ticket: 0,
                senders: Waiters::new(),
                receivers: Waiters::new(),
            }),
        }
    }

    pub(crate) fn len(&self) -> usize {
        lock(&self.queue).values.len()
    }

    pub(crate) fn try_transfer(
        &self,
        direction: Direction,
        slot: &mut Option<T>,
    ) -> Option<Status> {
        let transfer = {
            let _gate = lock(&self.gate);
            self.transfer_locked(direction, slot)?
        };
        if let Some(peer) = transfer.wake {
            peer.wake();
        }
        Some(transfer.status)
    }

    // The caller holds this channel's gate during the entire select scan.
    pub(crate) fn transfer_locked(
        &self,
        direction: Direction,
        slot: &mut Option<T>,
    ) -> Option<Transfer> {
        let mut queue = lock(&self.queue);
        match direction {
            Direction::Send => queue.send(self.capacity, slot),
            Direction::Receive => queue.receive(slot),
        }
    }

    pub(crate) fn register_locked(
        &self,
        direction: Direction,
        choice: &Arc<Choice>,
        index: usize,
        slot: &Arc<Mutex<Option<T>>>,
    ) -> Ticket {
        let mut queue = lock(&self.queue);
        let ticket = queue.next_ticket;
        queue.next_ticket += 1;
        queue.waiters(direction).insert(
            ticket,
            Waiter {
                choice: Arc::clone(choice),
                index,
                slot: Arc::clone(slot),
            },
        );
        ticket
    }

    // Called only after commit or cancellation. These entries can no
    // longer win, so deleting them does not change channel readiness.
    pub(crate) fn unlink(&self, direction: Direction, ticket: Ticket) {
        lock(&self.queue).waiters(direction).remove(&ticket);
    }

    pub(crate) fn close(&self) -> Result<(), CloseError> {
        let wake = {
            let _gate = lock(&self.gate);
            let mut queue = lock(&self.queue);
            if queue.closed {
                return Err(CloseError::Closed);
            }
            queue.closed = true;
            // Live waiting receivers imply an empty buffer. Waiting senders
            // keep their original values when close wins.
            let mut wake = Vec::new();
            let Queue {
                receivers, senders, ..
            } = &mut *queue;
            let receivers = std::mem::take(receivers).into_values();
            let senders = std::mem::take(senders).into_values();
            for waiter in receivers.chain(senders) {
                let winner = Winner {
                    index: waiter.index,
                    status: Status::Closed,
                };
                if waiter.choice.claim(winner, || {}) {
                    wake.push(waiter.choice);
                }
            }
            wake
        };
        Choice::wake_all(&wake);
        Ok(())
    }
}
