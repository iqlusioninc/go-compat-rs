//! Run without an executor where possible to control each poll and wake.
#![cfg(feature = "tokio")]

use std::convert::identity;
use std::error::Error;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::pin::pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Wake, Waker};
use std::time::Duration;

use go_compat_channel::{Channel, Select, TryRecvError, TrySendError};

struct Count(AtomicUsize);

impl Wake for Count {
    fn wake(self: Arc<Self>) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }
}

#[test]
fn dropping_an_unmatched_future_withdraws_the_case() {
    let channel = Channel::new(0);
    let mut cx = Context::from_waker(Waker::noop());
    {
        let mut send = pin!(channel.send_async(19));
        assert!(send.as_mut().poll(&mut cx).is_pending());
    }
    assert_eq!(channel.try_recv(), Err(TryRecvError::Empty));
    {
        let mut recv = pin!(channel.recv_async());
        assert!(recv.as_mut().poll(&mut cx).is_pending());
    }
    assert_eq!(channel.try_send(19), Err(TrySendError::Full(19)));
}

#[test]
fn canceling_readiness_retains_the_registration_and_committed_value() -> Result<(), Box<dyn Error>>
{
    let channel = Channel::new(0);
    let mut pending = Select::new().recv(&channel, identity).start();
    let count = Arc::new(Count(AtomicUsize::new(0)));
    let waker = Waker::from(Arc::clone(&count));
    let mut cx = Context::from_waker(&waker);
    {
        let mut ready = pin!(pending.ready());
        assert!(ready.as_mut().poll(&mut cx).is_pending());
        channel.try_send(23)?;
        assert_eq!(count.0.load(Ordering::Relaxed), 1);
        // Simulate an unrelated future winning before the next poll.
    }
    assert_eq!(pending.cancel(), Some(Some(23)));

    let mut pending = Select::new().recv(&channel, identity).start();
    {
        let mut ready = pin!(pending.ready());
        assert!(ready.as_mut().poll(&mut cx).is_pending());
    }
    channel.try_send(27)?;
    assert!(pin!(pending.ready()).as_mut().poll(&mut cx).is_ready());
    assert_eq!(pending.wait(), Some(27));
    Ok(())
}

struct Broken;

impl Wake for Broken {
    fn wake(self: Arc<Self>) {
        std::panic::resume_unwind(Box::new("failed wake"));
    }
}

struct SecondFailure;
struct BrokenPayload;

impl Wake for SecondFailure {
    fn wake(self: Arc<Self>) {
        std::panic::resume_unwind(Box::new(BrokenPayload));
    }
}

impl Drop for BrokenPayload {
    fn drop(&mut self) {
        std::panic::resume_unwind(Box::new("failed to drop panic payload"));
    }
}

#[test]
fn a_panicking_waker_does_not_interrupt_other_close_notifications() {
    let channel = Channel::<u32>::new(0);
    let broken = Waker::from(Arc::new(Broken));
    let second_failure = Waker::from(Arc::new(SecondFailure));
    let count = Arc::new(Count(AtomicUsize::new(0)));
    let good = Waker::from(Arc::clone(&count));
    let mut first = pin!(channel.recv_async());
    let mut extra = pin!(channel.recv_async());
    let mut next = pin!(channel.recv_async());
    assert!(
        first
            .as_mut()
            .poll(&mut Context::from_waker(&broken))
            .is_pending()
    );
    let mut cx = Context::from_waker(&good);
    assert!(
        extra
            .as_mut()
            .poll(&mut Context::from_waker(&second_failure))
            .is_pending()
    );
    assert!(next.as_mut().poll(&mut cx).is_pending());
    assert!(catch_unwind(AssertUnwindSafe(|| channel.close())).is_err());
    assert_eq!(count.0.load(Ordering::Relaxed), 1);
    assert_eq!(next.as_mut().poll(&mut cx), Poll::Ready(None));
    assert_eq!(extra.as_mut().poll(&mut cx), Poll::Ready(None));
    assert_eq!(first.as_mut().poll(&mut cx), Poll::Ready(None));
}

#[test]
fn tasks_rendezvous_without_blocking_a_single_thread_runtime() -> Result<(), Box<dyn Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?;
    runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), async {
            let channel = Channel::new(0);
            let producer = channel.clone();
            let task = tokio::spawn(async move {
                for n in 0..256 {
                    producer.send_async(n).await?;
                }
                producer.close()?;
                Ok::<_, Box<dyn Error + Send + Sync>>(())
            });
            for n in 0..256 {
                assert_eq!(channel.recv_async().await, Some(n));
            }
            assert_eq!(channel.recv_async().await, None);
            task.await?.map_err(|e| e.to_string())?;
            Ok::<_, Box<dyn Error>>(())
        })
        .await?
    })
}
