//! Real channel operations racing context cancellation without polling.
#![cfg(feature = "channel")]

use std::convert::identity;
use std::sync::{Arc, Barrier};
use std::thread;
use std::time::Duration;

use go_compat_channel::{Channel, Pending, Select, TryRecvError, TrySendError};
use go_compat_context::{Cause, Context, Error, SelectContextExt};

#[test]
fn cancellation_is_a_broadcast_and_releases_losing_cases() {
    let (root, cancel) = Context::background().with_cancel_cause();
    let (child, _) = root.with_cancel();
    let jobs = Channel::new(0);
    let stopped = || Select::new().recv(&jobs, |_| None).done(&child, Some);
    let waiters: Vec<_> = (0..32).map(|_| stopped().start()).collect();
    let sending = Select::new()
        .send(&jobs, 4, |_| None)
        .done(&child, Some)
        .start();
    // One receiver has already claimed the send. No later cancellation
    // can overwrite either side of that exchange.
    let cause: Cause = Arc::new(std::io::Error::other("shutdown"));
    cancel.cancel(Some(Arc::clone(&cause)));
    assert_eq!(sending.cancel(), Some(None));
    let results: Vec<_> = waiters.into_iter().map(Pending::cancel).collect();
    assert_eq!(results.iter().filter(|r| **r == Some(None)).count(), 1);
    assert_eq!(
        results
            .iter()
            .filter(|r| **r == Some(Some(Error::Canceled)))
            .count(),
        31
    );
    assert_eq!(jobs.try_send(5), Err(TrySendError::Full(5)));
    assert_eq!(jobs.try_recv(), Err(TryRecvError::Empty));
    assert_eq!(stopped().try_wait(), Some(Some(Error::Canceled)));
    assert!(child.cause().is_some_and(|c| Arc::ptr_eq(&c, &cause)));
}

#[test]
fn empty_and_detached_contexts_disable_the_done_case() {
    let (parent, cancel) = Context::background().with_cancel();
    cancel.cancel();
    let no_deadline = parent.without_cancel();
    assert_eq!(Select::new().done(&no_deadline, identity).try_wait(), None);
    assert_eq!(
        Select::new()
            .done(&Context::background(), identity)
            .try_wait(),
        None
    );
    let (late, _) = parent.with_cancel();
    assert_eq!(
        Select::new().done(&late, identity).try_wait(),
        Some(Error::Canceled)
    );
}

#[test]
fn deadline_releases_a_parked_sender() -> std::io::Result<()> {
    let (ctx, _) = Context::background().with_timeout(Duration::from_millis(10))?;
    let channel = Channel::new(0);
    let outcome = Select::new()
        .send(&channel, 17, |_| None)
        .done(&ctx, Some)
        .wait_timeout(Duration::from_secs(5));
    assert_eq!(outcome, Some(Some(Error::DeadlineExceeded)));
    assert_eq!(channel.try_recv(), Err(TryRecvError::Empty));
    Ok(())
}

#[test]
fn registration_cannot_miss_a_concurrent_cancel() {
    let pairs: Vec<_> = (0..256)
        .map(|_| Context::background().with_cancel())
        .collect();
    let barrier = Barrier::new(2);
    let results = thread::scope(|scope| {
        scope.spawn(|| {
            for (_, cancel) in &pairs {
                barrier.wait();
                cancel.cancel();
            }
        });
        let mut results = Vec::new();
        for (ctx, _) in &pairs {
            barrier.wait();
            results.push(Select::new().done(ctx, identity).start());
        }
        results
    });
    for pending in results {
        assert_eq!(pending.cancel(), Some(Error::Canceled));
    }
}

#[cfg(feature = "tokio")]
#[test]
fn cancellation_wakes_a_pending_async_select() {
    use std::pin::pin;
    use std::task::{Context as TaskContext, Poll, Waker};
    let (ctx, cancel) = Context::background().with_cancel();
    let channel = Channel::<i64>::new(0);
    let selection = Select::new().recv(&channel, |_| None).done(&ctx, Some);
    let mut future = pin!(selection.wait_async());
    let mut cx = TaskContext::from_waker(Waker::noop());
    assert_eq!(future.as_mut().poll(&mut cx), Poll::Pending);
    cancel.cancel();
    assert_eq!(
        future.as_mut().poll(&mut cx),
        Poll::Ready(Some(Error::Canceled))
    );
    assert_eq!(channel.try_send(3), Err(TrySendError::Full(3)));
}
