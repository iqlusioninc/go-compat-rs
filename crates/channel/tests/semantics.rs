//! Repeatable channel schedules. `start` registers a case before returning,
//! so these checks need no sleeps or assumptions about thread scheduling.

use std::convert::identity;
use std::error::Error;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use go_compat_channel::{Channel, CloseError, Select, SendError, TryRecvError, TrySendError};

#[test]
fn close_releases_each_waiter_and_preserves_unsent_values() -> Result<(), Box<dyn Error>> {
    let channel = Channel::new(1);
    channel.send(0)?;
    let sends: Vec<_> = (1..=64)
        .map(|n| Select::new().send(&channel, n, identity).start())
        .collect();
    assert_eq!(channel.len(), 1);
    channel.clone().close()?;
    assert_eq!(channel.close(), Err(CloseError::Closed));
    for (n, send) in (1..).zip(sends) {
        assert_eq!(send.cancel(), Some(Err(SendError(n))));
    }
    assert_eq!(channel.iter().collect::<Vec<_>>(), [0]);
    assert_eq!(channel.recv(), None);
    assert_eq!(channel.try_send(7), Err(TrySendError::Closed(7)));

    let channel = Channel::<u32>::new(0);
    let receives: Vec<_> = (0..64)
        .map(|_| Select::new().recv(&channel, identity).start())
        .collect();
    channel.close()?;
    for receive in receives {
        assert_eq!(receive.cancel(), Some(None));
    }
    Ok(())
}

#[test]
fn oldest_blocked_sender_refills_each_free_slot() -> Result<(), Box<dyn Error>> {
    let channel = Channel::new(2);
    channel.send(1)?;
    channel.send(2)?;
    let first = Select::new().send(&channel, 3, identity).start();
    let second = Select::new().send(&channel, 4, identity).start();
    assert_eq!(channel.try_recv(), Ok(1));
    assert_eq!(first.cancel(), Some(Ok(())));
    assert_eq!(channel.try_send(5), Err(TrySendError::Full(5)));
    assert_eq!(channel.try_recv(), Ok(2));
    assert_eq!(second.cancel(), Some(Ok(())));
    channel.close()?;
    assert_eq!((&channel).into_iter().collect::<Vec<_>>(), [3, 4]);
    Ok(())
}

#[test]
fn nil_empty_and_timed_out_selects_leave_no_waiters() {
    let nil = Channel::<u32>::default();
    let channel = Channel::new(0);
    assert!(nil.is_nil());
    assert_eq!(nil.close(), Err(CloseError::Nil));
    assert_eq!(Select::<u32>::new().try_wait(), None);
    assert_eq!(Select::new().recv(&nil, identity).start().cancel(), None);
    assert_eq!(
        Select::new()
            .recv(&channel, identity)
            .wait_timeout(Duration::ZERO),
        None
    );
    assert_eq!(
        Select::new()
            .send(&channel, 9, identity)
            .wait_timeout(Duration::from_millis(1)),
        None
    );
    assert_eq!(channel.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(channel.try_send(1), Err(TrySendError::Full(1)));
}

#[test]
fn a_select_cannot_match_itself_through_a_clone() -> Result<(), Box<dyn Error>> {
    let channel = Channel::new(0);
    let alias = channel.clone();
    let choose = || {
        Select::new()
            .send(&channel, 123, |_| None)
            .recv(&alias, identity)
    };
    assert_eq!(choose().try_wait(), None);
    assert_eq!(choose().start().cancel(), None);
    let pending = choose().start();
    alias.try_send(99)?;
    assert_eq!(channel.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(pending.cancel(), Some(Some(99)));
    let next = choose().start();
    assert_eq!(channel.try_recv(), Ok(123));
    assert_eq!(next.cancel(), Some(None));
    Ok(())
}

#[test]
fn cleanup_of_repeated_arms_cannot_remove_a_later_waiter() -> Result<(), Box<dyn Error>> {
    let c = Channel::new(0);
    let old = Select::new().recv(&c, identity).recv(&c, identity).start();
    c.try_send(10)?;
    // Before old is collected, its other arm is already ineligible.
    assert_eq!(c.try_send(11), Err(TrySendError::Full(11)));
    let next = Select::new().recv(&c, identity).start();
    assert_eq!(old.wait(), Some(10));
    c.try_send(12)?;
    assert_eq!(next.wait(), Some(12));
    let losing = Select::new()
        .send(&c, 1, identity)
        .send(&c, 2, identity)
        .start();
    drop(losing);
    assert_eq!(c.try_recv(), Err(TryRecvError::Empty));
    Ok(())
}

#[test]
fn callbacks_and_losing_values_can_reenter_channels() -> Result<(), Box<dyn Error>> {
    struct CloseOnDrop<'a>(&'a Channel<()>);
    impl Drop for CloseOnDrop<'_> {
        fn drop(&mut self) {
            assert_eq!(self.0.close(), Ok(()));
        }
    }
    let closed = Channel::new(0);
    let work = Channel::new(0);
    let value = String::from("borrowed");
    let ready = Channel::new(0);
    let pending = Select::new()
        .send(&work, CloseOnDrop(&closed), |_| unreachable!("losing send"))
        .recv(&closed, |_| unreachable!("losing receive"))
        .recv(&ready, |item| {
            assert_eq!(ready.close(), Ok(()));
            item
        })
        .start();
    ready
        .try_send(value.as_str())
        .map_err(|_| "no waiting receiver")?;
    assert_eq!(pending.wait(), Some("borrowed"));
    assert_eq!(closed.try_recv(), Err(TryRecvError::Closed));
    assert!(matches!(work.try_recv(), Err(TryRecvError::Empty)));
    Ok(())
}

#[test]
fn competing_ready_cases_transfer_exactly_one_value() -> Result<(), Box<dyn Error>> {
    let a = Channel::<u8>::new(1);
    let b = Channel::<&str>::new(1);
    for _ in 0..128 {
        a.try_send(1)?;
        b.try_send("x")?;
        let first = Select::new()
            .recv(&a, |item| {
                assert_eq!(item, Some(1));
                true
            })
            .recv(&b, |item| {
                assert_eq!(item, Some("x"));
                false
            })
            .try_wait()
            .ok_or("neither ready case won")?;
        if first {
            assert_eq!(b.try_recv(), Ok("x"));
        } else {
            assert_eq!(a.try_recv(), Ok(1));
        }
        assert!(a.is_empty());
        assert!(b.is_empty());
    }
    Ok(())
}

#[test]
fn crossed_selects_commit_once_in_opposite_lock_orders() -> Result<(), &'static str> {
    let a = Channel::new(0);
    let b = Channel::new(0);
    let exchange = |outgoing: &Channel<usize>, incoming: &Channel<usize>| {
        (0..256)
            .map(|n| {
                Select::new()
                    .send(outgoing, n, |sent| {
                        assert!(sent.is_ok());
                        true
                    })
                    .recv(incoming, |v| {
                        assert_eq!(v, Some(n));
                        false
                    })
                    .wait_timeout(Duration::from_secs(5))
                    .ok_or("crossed selects stalled")
            })
            .collect::<Result<Vec<_>, _>>()
    };
    thread::scope(|scope| {
        let other = scope.spawn(|| exchange(&b, &a));
        let local = exchange(&a, &b)?;
        let remote = other.join().map_err(|_| "exchange panicked")??;
        for (sent, received) in local.into_iter().zip(remote) {
            assert_ne!(sent, received);
        }
        Ok(())
    })
}

#[test]
fn cancel_racing_a_peer_never_loses_a_committed_value() -> Result<(), &'static str> {
    let first = Channel::new(0);
    let second = Channel::new(0);
    let begin = Barrier::new(2);
    let end = Barrier::new(2);
    thread::scope(|scope| {
        let sender = scope.spawn(|| {
            (0..256)
                .map(|n| {
                    begin.wait();
                    let sent = if n % 2 == 0 {
                        first.try_send(n)
                    } else {
                        second.try_send(n)
                    };
                    end.wait();
                    sent.is_ok()
                })
                .collect::<Vec<_>>()
        });
        let results: Vec<_> = (0..256)
            .map(|_| {
                let selection = Select::new()
                    .recv(&first, identity)
                    .recv(&second, identity)
                    .start();
                begin.wait();
                let result = selection.cancel();
                end.wait();
                result
            })
            .collect();
        let sends = sender.join().map_err(|_| "sender panicked")?;
        for (n, (sent, value)) in sends.into_iter().zip(results).enumerate() {
            assert_eq!(value, sent.then_some(Some(n)));
        }
        Ok(())
    })
}

#[test]
fn concurrent_producers_and_consumers_neither_drop_nor_duplicate() -> Result<(), &'static str> {
    for capacity in [0, 1, 7] {
        let c = Channel::new(capacity);
        let mut values = thread::scope(|scope| {
            let receiver = scope.spawn(|| c.iter().collect::<Vec<_>>());
            let second = scope.spawn(|| c.iter().collect::<Vec<_>>());
            thread::scope(|writers| {
                for start in [0, 500] {
                    let output = c.clone();
                    writers.spawn(move || {
                        for value in start..start + 500 {
                            assert!(output.send(value).is_ok());
                        }
                    });
                }
            });
            c.close().map_err(|_| "already closed")?;
            let mut values = receiver.join().map_err(|_| "receiver panicked")?;
            values.extend(second.join().map_err(|_| "receiver panicked")?);
            Ok::<_, &'static str>(values)
        })?;
        values.sort_unstable();
        assert!(values.into_iter().eq(0..1000));
    }
    Ok(())
}

#[test]
fn canceled_payloads_are_released_behind_a_live_head() {
    let channel = Channel::new(0);
    let head = Select::new().send(&channel, Arc::new(0), identity).start();
    let payload = Arc::new(1);
    for _ in 0..1024 {
        let tail = Select::new()
            .send(&channel, Arc::clone(&payload), identity)
            .send(&channel, Arc::clone(&payload), identity)
            .start();
        drop(tail);
        assert_eq!(Arc::strong_count(&payload), 1);
    }
    assert_eq!(channel.try_recv(), Ok(Arc::new(0)));
    assert_eq!(head.cancel(), Some(Ok(())));
}
