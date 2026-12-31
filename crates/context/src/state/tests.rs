use std::error::Error as StdError;
use std::fmt;
use std::io;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use super::*;
use crate::Context;
use crate::timer::queue;

const LIMIT: Duration = Duration::from_secs(5);
const HOUR: Duration = Duration::from_secs(3_600);

fn registration(ctx: &Context) -> io::Result<&Registration> {
    ctx.registration
        .as_deref()
        .ok_or_else(|| io::Error::other("missing context registration"))
}

fn fire(ctx: &Context) -> io::Result<Timer> {
    let registration = registration(ctx)?;
    Ok(queue()?.insert(
        Instant::now(),
        &registration.tree,
        &registration.signal,
        Cancellation::new(Error::DeadlineExceeded, None),
    ))
}

fn assert_later_deadline_fires() -> Result<(), Box<dyn StdError>> {
    let (ctx, _) = Context::background().with_cancel();
    let _scheduled = fire(&ctx)?;
    let (sender, receiver) = mpsc::channel();
    let waiter = thread::spawn(move || {
        let _ = sender.send(ctx.wait());
    });
    assert_eq!(receiver.recv_timeout(LIMIT)?, Error::DeadlineExceeded);
    assert!(waiter.join().is_ok());
    Ok(())
}

#[derive(Debug)]
struct PanicOnDrop(mpsc::Sender<()>);

impl fmt::Display for PanicOnDrop {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("test cancellation cause")
    }
}

impl StdError for PanicOnDrop {}

impl Drop for PanicOnDrop {
    #[expect(
        clippy::panic,
        reason = "exercise isolation from a user cause destructor"
    )]
    fn drop(&mut self) {
        let _ = self.0.send(());
        panic!("test cause destructor");
    }
}

#[test]
fn deadline_worker_survives_discarded_cause_panics() -> Result<(), Box<dyn StdError>> {
    let (root, _) = Context::background().with_cancel();
    let (dropped, observed) = mpsc::channel();
    let (first, _) = root.with_timeout_cause(HOUR, Some(Arc::new(PanicOnDrop(dropped.clone()))))?;
    let (second, _) =
        root.with_timeout_cause(HOUR, Some(Arc::new(PanicOnDrop(dropped.clone()))))?;
    let _scheduled = fire(&root)?;
    observed.recv_timeout(LIMIT)?;
    observed.recv_timeout(LIMIT)?;
    assert_eq!(first.err(), Some(Error::DeadlineExceeded));
    assert_eq!(second.err(), Some(Error::DeadlineExceeded));

    // A timed entry whose signal has just been unlinked can reach the
    // worker after its registration is gone.
    let unrelated = Arc::new(Signal::default());
    let _discarded = queue()?.insert(
        Instant::now(),
        &registration(&root)?.tree,
        &unrelated,
        Cancellation::new(
            Error::DeadlineExceeded,
            Some(Arc::new(PanicOnDrop(dropped))),
        ),
    );
    observed.recv_timeout(LIMIT)?;
    assert_later_deadline_fires()
}

#[cfg(feature = "tokio")]
#[test]
fn deadline_worker_notifies_peers_despite_a_panicking_waker() -> Result<(), Box<dyn StdError>> {
    use std::future::Future;
    use std::pin::pin;
    use std::task::{Context as TaskContext, Poll, Wake, Waker};

    struct BadWake {
        blocking: Mutex<mpsc::Receiver<Error>>,
        observed: mpsc::Sender<Result<Error, mpsc::RecvTimeoutError>>,
    }

    impl Wake for BadWake {
        #[expect(clippy::panic, reason = "exercise isolation from an executor waker")]
        fn wake(self: Arc<Self>) {
            let _ = self.observed.send(lock(&self.blocking).recv_timeout(LIMIT));
            panic!("test executor waker");
        }
    }

    struct ReportWake(mpsc::Sender<&'static str>, &'static str);

    impl Wake for ReportWake {
        fn wake(self: Arc<Self>) {
            let _ = self.0.send(self.1);
        }
    }

    let (root, _) = Context::background().with_cancel();
    let (sibling, _) = root.with_cancel();
    let (blocking, _) = root.with_cancel();
    let signal = Arc::clone(&registration(&blocking)?.signal);
    let (started, parked) = mpsc::channel();
    let (unblocked, result) = mpsc::channel();
    let thread = thread::spawn(move || {
        // Publish this handshake while holding the same mutex used by
        // cancellation. The worker cannot publish until we enter wait.
        let state = lock(&signal.state);
        let _ = started.send(());
        let state = signal
            .ready
            .wait_while(state, |state| state.cancellation.is_none())
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(event) = state.cancellation.as_ref() {
            let _ = unblocked.send(event.error);
        }
    });
    parked.recv_timeout(LIMIT)?;

    let (reported, did_panic) = mpsc::channel();
    let bad = Waker::from(Arc::new(BadWake {
        blocking: Mutex::new(result),
        observed: reported,
    }));
    let (wake, awakened) = mpsc::channel();
    let peer = Waker::from(Arc::new(ReportWake(wake.clone(), "same signal")));
    let other = Waker::from(Arc::new(ReportWake(wake, "sibling")));
    let mut dangerous = pin!(root.wait_async());
    let mut same_signal = pin!(root.wait_async());
    let mut different_signal = pin!(sibling.wait_async());
    assert_eq!(
        dangerous.as_mut().poll(&mut TaskContext::from_waker(&bad)),
        Poll::Pending
    );
    assert_eq!(
        same_signal
            .as_mut()
            .poll(&mut TaskContext::from_waker(&peer)),
        Poll::Pending
    );
    assert_eq!(
        different_signal
            .as_mut()
            .poll(&mut TaskContext::from_waker(&other)),
        Poll::Pending
    );

    let _scheduled = fire(&root)?;
    assert_eq!(did_panic.recv_timeout(LIMIT)?, Ok(Error::DeadlineExceeded));
    let reports = HashSet::from([awakened.recv_timeout(LIMIT)?, awakened.recv_timeout(LIMIT)?]);
    assert_eq!(reports, HashSet::from(["same signal", "sibling"]));
    assert_eq!(
        same_signal
            .as_mut()
            .poll(&mut TaskContext::from_waker(&peer)),
        Poll::Ready(Error::DeadlineExceeded)
    );
    assert_eq!(
        different_signal
            .as_mut()
            .poll(&mut TaskContext::from_waker(&other)),
        Poll::Ready(Error::DeadlineExceeded)
    );
    assert!(thread.join().is_ok());
    assert_later_deadline_fires()
}

#[cfg(feature = "channel")]
#[test]
fn observing_cancellation_commits_existing_done_cases() -> io::Result<()> {
    use crate::SelectContextExt;
    use go_compat_channel::{Channel, Select, TrySendError};

    let check = |observe: fn(&Context)| -> io::Result<()> {
        let (ctx, _) = Context::background().with_cancel();
        let input = Channel::new(0);
        let pending = Select::new().recv(&input, Ok).done(&ctx, Err).start();
        // Pause between publication under the tree lock and the later
        // out-of-lock notifications. No other thread can fix the ordering.
        registration(&ctx)?
            .signal
            .publish(Cancellation::new(Error::Canceled, None));
        observe(&ctx);
        assert_eq!(input.try_send(1), Err(TrySendError::Full(1)));
        assert_eq!(pending.cancel(), Some(Err(Error::Canceled)));
        Ok(())
    };
    check(|ctx| assert_eq!(ctx.err(), Some(Error::Canceled)))?;
    check(|ctx| assert!(ctx.cause().is_some()))?;
    check(|ctx| assert!(ctx.done().is_some_and(|done| done.is_ready())))?;
    check(|ctx| assert_eq!(ctx.wait(), Error::Canceled))?;
    #[cfg(feature = "tokio")]
    check(|ctx| {
        use std::pin::pin;
        use std::task::{Context as TaskContext, Poll, Waker};
        let mut cx = TaskContext::from_waker(Waker::noop());
        assert_eq!(
            pin!(ctx.wait_async()).as_mut().poll(&mut cx),
            Poll::Ready(Error::Canceled)
        );
    })?;
    Ok(())
}
