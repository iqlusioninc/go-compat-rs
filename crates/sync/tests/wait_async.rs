//! Poll wait group futures directly to control cancellation and reuse.
#![cfg(feature = "tokio")]

use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Wake, Waker};

use go_compat_sync::{WaitGroup, WaitGroupError};

#[derive(Default)]
struct Counter(AtomicUsize);

impl Wake for Counter {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn a_woken_future_finishes_its_generation_before_reuse() -> Result<(), WaitGroupError> {
    let group = WaitGroup::new();
    let task = group.task()?;
    let counter = Arc::new(Counter::default());
    let waker = Waker::from(Arc::clone(&counter));
    let mut cx = Context::from_waker(&waker);
    let mut first = pin!(group.wait_async());
    assert!(first.as_mut().poll(&mut cx).is_pending());
    {
        let mut second = pin!(group.wait_async());
        assert!(second.as_mut().poll(&mut cx).is_pending());
        drop(task);
        assert_eq!(counter.0.load(Ordering::Relaxed), 2);
        assert_eq!(group.add(1), Err(WaitGroupError::AddWhileWaiting));
        assert!(first.as_mut().poll(&mut cx).is_ready());
        assert_eq!(group.add(1), Err(WaitGroupError::AddWhileWaiting));
        // Cancel the second future after it was notified.
    }
    group.add(1)?;
    group.done()?;
    assert!(pin!(group.wait_async()).as_mut().poll(&mut cx).is_ready());
    Ok(())
}

#[test]
fn dropping_a_waiter_withdraws_its_notification() -> Result<(), WaitGroupError> {
    let group = WaitGroup::new();
    group.add(1)?;
    let counter = Arc::new(Counter::default());
    let waker = Waker::from(Arc::clone(&counter));
    let mut cx = Context::from_waker(&waker);
    {
        let mut first = pin!(group.wait_async());
        assert!(first.as_mut().poll(&mut cx).is_pending());
    }
    group.done()?;
    assert_eq!(counter.0.load(Ordering::Relaxed), 0);
    drop(group.task()?);
    Ok(())
}

struct Reenter(WaitGroup);

impl Wake for Reenter {
    fn wake(self: Arc<Self>) {
        self.0.wait();
        std::panic::resume_unwind(Box::new("test waker"));
    }
}

#[test]
fn a_waker_can_reenter_the_group_and_cannot_strand_peers() -> Result<(), WaitGroupError> {
    let group = WaitGroup::new();
    let task = group.task()?;
    let bad = Waker::from(Arc::new(Reenter(group.clone())));
    let mut first = pin!(group.wait_async());
    assert!(
        first
            .as_mut()
            .poll(&mut Context::from_waker(&bad))
            .is_pending()
    );

    let count = Arc::new(Counter::default());
    let waker = Waker::from(Arc::clone(&count));
    let mut cx = Context::from_waker(&waker);
    let mut second = pin!(group.wait_async());
    assert!(second.as_mut().poll(&mut cx).is_pending());
    drop(task);
    assert_eq!(count.0.load(Ordering::Relaxed), 1);
    assert!(first.as_mut().poll(&mut cx).is_ready());
    assert!(second.as_mut().poll(&mut cx).is_ready());
    Ok(())
}
