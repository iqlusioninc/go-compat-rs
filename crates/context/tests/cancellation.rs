//! Cancellation, registration lifetime, and asynchronous wait tests.

use std::io;
use std::sync::{Arc, Barrier, mpsc};
use std::thread;
use std::time::Duration;

use go_compat_context::{Cause, Context, Error};

const HOUR: Duration = Duration::from_secs(3_600);

#[test]
fn wait_broadcasts_to_independent_handles() -> io::Result<()> {
    let (ctx, cancel) = Context::background().with_cancel();
    let done = ctx.done().ok_or_else(|| io::Error::other("missing Done"))?;
    assert!(!done.is_ready());

    let start = Barrier::new(3);
    let (tx, rx) = mpsc::channel();
    thread::scope(|scope| {
        let first = tx.clone();
        scope.spawn(|| {
            start.wait();
            assert!(tx.send(ctx.wait()).is_ok());
        });
        let start = &start;
        scope.spawn(move || {
            start.wait();
            assert!(first.send(done.wait()).is_ok());
        });
        start.wait();
        cancel.cancel();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Error::Canceled));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(Error::Canceled));
    });
    Ok(())
}

#[test]
fn racing_parent_and_child_preserve_the_winning_cause() -> io::Result<()> {
    let (parent, cancel_parent) = Context::background().with_cancel_cause();
    let (child, cancel_child) = parent.with_cancel_cause();
    let (sibling, _) = parent.with_cancel();
    let parent_cause: Cause = Arc::new(io::Error::other("parent"));
    let child_cause: Cause = Arc::new(io::Error::other("child"));

    let start = Barrier::new(3);
    thread::scope(|scope| {
        scope.spawn(|| {
            start.wait();
            cancel_parent.cancel(Some(Arc::clone(&parent_cause)));
        });
        scope.spawn(|| {
            start.wait();
            cancel_child.cancel(Some(Arc::clone(&child_cause)));
        });
        start.wait();
    });

    assert_eq!(child.err(), Some(Error::Canceled));
    assert_eq!(sibling.err(), Some(Error::Canceled));
    let sibling_cause = sibling
        .cause()
        .ok_or_else(|| io::Error::other("sibling cause missing"))?;
    assert!(Arc::ptr_eq(&sibling_cause, &parent_cause));
    let winner = child
        .cause()
        .ok_or_else(|| io::Error::other("child cause missing"))?;
    assert!(Arc::ptr_eq(&winner, &child_cause) || Arc::ptr_eq(&winner, &parent_cause));
    let (late, _) = child.with_cancel();
    let inherited = late
        .cause()
        .ok_or_else(|| io::Error::other("inherited cause missing"))?;
    assert!(Arc::ptr_eq(&inherited, &winner));
    Ok(())
}

#[test]
fn dropping_handles_keeps_a_live_descendant_connected_to_its_deadline() -> io::Result<()> {
    let (ctx, cancel) = Context::background().with_timeout(Duration::from_millis(10))?;
    let (child, child_cancel) = ctx.with_cancel();
    let done = child
        .done()
        .ok_or_else(|| io::Error::other("missing Done"))?;
    drop(ctx);
    drop(cancel);
    drop(child);
    drop(child_cancel);
    assert_eq!(done.wait(), Error::DeadlineExceeded);
    Ok(())
}

#[test]
fn canceled_and_dropped_branches_release_timer_causes() -> io::Result<()> {
    let custom: Cause = Arc::new(io::Error::other("owned by timer"));
    let weak = Arc::downgrade(&custom);
    let (ctx, cancel) = Context::background().with_timeout_cause(HOUR, Some(custom))?;
    assert!(weak.upgrade().is_some());
    cancel.cancel();
    assert!(weak.upgrade().is_none());
    assert_eq!(ctx.err(), Some(Error::Canceled));

    let custom: Cause = Arc::new(io::Error::other("owned by ancestor timer"));
    let weak = Arc::downgrade(&custom);
    let (root, cancel) = Context::background().with_timeout_cause(HOUR, Some(custom))?;
    let mut leaf = root.clone();
    for _ in 0..10_000 {
        (leaf, _) = leaf.with_cancel();
    }
    drop(root);
    drop(cancel);
    assert!(weak.upgrade().is_some());
    drop(leaf);
    assert!(weak.upgrade().is_none());
    Ok(())
}

#[test]
fn cancellation_walks_deep_trees() {
    let (ctx, cancel) = Context::background().with_cancel();
    let mut leaf = ctx.clone();
    for _ in 0..10_000 {
        (leaf, _) = leaf.with_cancel();
    }
    cancel.cancel();
    assert_eq!(leaf.wait(), Error::Canceled);
}

#[cfg(feature = "tokio")]
#[test]
fn async_wait_broadcasts_and_unregisters_dropped_futures() -> io::Result<()> {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::task::{Context as TaskContext, Poll, Wake, Waker};

    #[derive(Default)]
    struct CountWakes(AtomicUsize);

    impl Wake for CountWakes {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    let (ctx, cancel) = Context::background().with_cancel();
    let done = ctx.done().ok_or_else(|| io::Error::other("missing Done"))?;
    let first_count = Arc::new(CountWakes::default());
    let first_waker = Waker::from(Arc::clone(&first_count));
    let mut first_task = TaskContext::from_waker(&first_waker);
    let mut first = pin!(ctx.wait_async());
    assert_eq!(first.as_mut().poll(&mut first_task), Poll::Pending);

    let second_count = Arc::new(CountWakes::default());
    let second_waker = Waker::from(Arc::clone(&second_count));
    let mut second_task = TaskContext::from_waker(&second_waker);
    let mut second = pin!(done.wait_async());
    assert_eq!(second.as_mut().poll(&mut second_task), Poll::Pending);

    let dropped_count = Arc::new(CountWakes::default());
    {
        let waker = Waker::from(Arc::clone(&dropped_count));
        let mut task = TaskContext::from_waker(&waker);
        let mut waiting = pin!(ctx.wait_async());
        assert_eq!(waiting.as_mut().poll(&mut task), Poll::Pending);
    }

    cancel.cancel();
    assert_eq!(first_count.0.load(Ordering::Relaxed), 1);
    assert_eq!(second_count.0.load(Ordering::Relaxed), 1);
    assert_eq!(dropped_count.0.load(Ordering::Relaxed), 0);
    assert_eq!(
        first.as_mut().poll(&mut first_task),
        Poll::Ready(Error::Canceled)
    );
    assert_eq!(
        second.as_mut().poll(&mut second_task),
        Poll::Ready(Error::Canceled)
    );

    let mut late = pin!(done.wait_async());
    assert_eq!(
        late.as_mut().poll(&mut first_task),
        Poll::Ready(Error::Canceled)
    );
    Ok(())
}

#[cfg(feature = "tokio")]
#[test]
fn disabled_cancellation_never_wins_an_async_race() {
    use std::pin::pin;
    use std::task::{Context as TaskContext, Waker};
    let (parent, cancel) = Context::background().with_cancel();
    let detached = parent.without_cancel();
    cancel.cancel();
    for ctx in [Context::background(), Context::todo(), detached] {
        assert!(ctx.done().is_none());
        let mut wait = pin!(ctx.wait_async());
        let mut cx = TaskContext::from_waker(Waker::noop());
        assert!(wait.as_mut().poll(&mut cx).is_pending());
    }
}
