//! Differential checks against modern Go timer channels.

use std::error::Error;
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use go_compat_timer::{InvalidPeriod, ManualClock, Ticker, Timer};

const GO_VECTORS: &str = include_str!("fixtures/go.tsv");

#[test]
fn go_timer_and_ticker_vectors_match() -> Result<(), Box<dyn Error>> {
    let mut scenario = "";
    let mut clock = ManualClock::new();
    let mut timer: Option<Timer> = None;
    let mut ticker: Option<Ticker> = None;
    let mut scenario_count = 0;
    for (line_number, line) in GO_VECTORS.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        let [operation, arg, expected] = fields.as_slice() else {
            return Err(format!("malformed row {}", line_number + 1).into());
        };
        if *operation == "scenario" {
            scenario = arg;
            clock = ManualClock::new();
            timer = None;
            ticker = None;
            scenario_count += 1;
            continue;
        }
        let nanos: i64 = arg.parse()?;
        let result = match *operation {
            "advance" => {
                clock.advance(Duration::from_nanos(u64::try_from(nanos)?));
                "-".into()
            }
            "timer-new" => {
                timer = Some(Timer::with_clock(nanos, &clock));
                "-".into()
            }
            "timer-recv" => received(timer.as_ref().ok_or("missing timer")?.try_recv()),
            "timer-stop" => timer.as_ref().ok_or("missing timer")?.stop().to_string(),
            "timer-reset" => timer
                .as_ref()
                .ok_or("missing timer")?
                .reset(nanos)
                .to_string(),
            "ticker-new" => match Ticker::with_clock(nanos, &clock) {
                Ok(new_ticker) => {
                    ticker = Some(new_ticker);
                    "ok".into()
                }
                Err(InvalidPeriod) => "invalid".into(),
            },
            "ticker-recv" => received(ticker.as_ref().ok_or("missing ticker")?.try_recv()),
            "ticker-stop" => {
                ticker.as_ref().ok_or("missing ticker")?.stop();
                "-".into()
            }
            "ticker-reset" => match ticker.as_ref().ok_or("missing ticker")?.reset(nanos) {
                Ok(()) => "ok".into(),
                Err(InvalidPeriod) => "invalid".into(),
            },
            operation => return Err(format!("unknown operation {operation}").into()),
        };
        assert_eq!(
            result,
            *expected,
            "{scenario}, line {}: {operation}({nanos})",
            line_number + 1
        );
    }
    assert_eq!(scenario_count, 6);
    Ok(())
}

fn received(timestamp: Option<Duration>) -> String {
    timestamp.map_or_else(|| "-".into(), |stamp| stamp.as_nanos().to_string())
}

#[test]
fn blocking_receive_uses_the_replacement_deadline() -> Result<(), Box<dyn Error>> {
    let clock = ManualClock::new();
    let timer = Arc::new(Timer::with_clock(10, &clock));
    let receiver = Arc::clone(&timer);
    let (starting, started) = mpsc::channel();
    let (sender, result) = mpsc::channel();
    let thread = thread::spawn(move || {
        if starting.send(()).is_ok() {
            let _ = sender.send(receiver.recv());
        }
    });
    let timeout = Duration::from_secs(2);
    started.recv_timeout(timeout)?;
    clock.advance(Duration::from_nanos(2));
    assert!(timer.reset(20));
    clock.advance(Duration::from_nanos(20));
    assert_eq!(result.recv_timeout(timeout)?, Duration::from_nanos(22));
    assert!(thread.join().is_ok());
    assert!(!timer.stop());
    Ok(())
}

#[test]
fn system_clock_receives_after_the_delay() {
    let start = Instant::now();
    let timer = Timer::new(1_000_000);
    let _ = timer.recv();
    assert!(start.elapsed() >= Duration::from_millis(1));
    assert_eq!(timer.try_recv(), None);
}

#[test]
fn very_large_clock_advances_keep_the_ticker_phase() -> Result<(), InvalidPeriod> {
    let clock = ManualClock::new();
    let ticker = Ticker::with_clock(3, &clock)?;
    let almost_max = Duration::MAX.saturating_sub(Duration::from_nanos(2));
    assert_eq!(clock.advance(almost_max), almost_max);
    assert_eq!(ticker.try_recv(), Some(Duration::from_nanos(3)));
    assert_eq!(ticker.try_recv(), None);
    assert_eq!(clock.advance(Duration::from_nanos(10)), Duration::MAX);
    assert_eq!(ticker.try_recv(), Some(Duration::MAX));
    assert_eq!(ticker.try_recv(), None);
    let timer = Timer::with_clock(1, &clock);
    assert_eq!(timer.try_recv(), None);
    assert!(timer.reset(0));
    assert_eq!(timer.try_recv(), Some(Duration::MAX));
    Ok(())
}

#[cfg(feature = "tokio")]
mod asynchronous {
    use std::future::Future;
    use std::pin::pin;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::task::{Context, Poll, Wake, Waker};

    use super::*;

    #[derive(Default)]
    struct Signal(AtomicBool);

    impl Wake for Signal {
        fn wake(self: Arc<Self>) {
            self.wake_by_ref();
        }

        fn wake_by_ref(self: &Arc<Self>) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    #[test]
    fn pending_receives_wake_and_discard_stale_deadlines() {
        let clock = ManualClock::new();
        let timer = Timer::with_clock(5, &clock);
        let signal = Arc::new(Signal::default());
        let waker = Waker::from(Arc::clone(&signal));
        let mut task = Context::from_waker(&waker);
        let mut future = pin!(timer.recv_async());
        assert!(future.as_mut().poll(&mut task).is_pending());

        clock.advance(Duration::from_nanos(5));
        assert!(signal.0.swap(false, Ordering::Relaxed));
        assert!(timer.stop());
        assert!(future.as_mut().poll(&mut task).is_pending());

        assert!(!timer.reset(3));
        assert!(signal.0.swap(false, Ordering::Relaxed));
        assert!(future.as_mut().poll(&mut task).is_pending());
        clock.advance(Duration::from_nanos(3));
        assert!(signal.0.swap(false, Ordering::Relaxed));
        assert_eq!(
            future.as_mut().poll(&mut task),
            Poll::Ready(Duration::from_nanos(8))
        );
        assert_eq!(timer.try_recv(), None);
    }

    #[test]
    fn competing_receivers_consume_one_event_per_schedule() {
        let clock = ManualClock::new();
        let timer = Timer::with_clock(5, &clock);
        let mut task = Context::from_waker(Waker::noop());
        let mut first = pin!(timer.recv_async());
        let mut second = pin!(timer.recv_async());
        assert!(first.as_mut().poll(&mut task).is_pending());
        assert!(second.as_mut().poll(&mut task).is_pending());

        clock.advance(Duration::from_nanos(9));
        assert_eq!(
            first.as_mut().poll(&mut task),
            Poll::Ready(Duration::from_nanos(5))
        );
        assert!(second.as_mut().poll(&mut task).is_pending());

        assert!(!timer.reset(3));
        assert!(second.as_mut().poll(&mut task).is_pending());
        clock.advance(Duration::from_nanos(3));
        assert_eq!(
            second.as_mut().poll(&mut task),
            Poll::Ready(Duration::from_nanos(12))
        );
        assert_eq!(timer.try_recv(), None);
    }

    #[test]
    fn dropping_a_pending_receive_preserves_the_tick() -> Result<(), InvalidPeriod> {
        let clock = ManualClock::new();
        let ticker = Ticker::with_clock(5, &clock)?;
        let mut task = Context::from_waker(Waker::noop());
        {
            let mut future = pin!(ticker.recv_async());
            assert!(future.as_mut().poll(&mut task).is_pending());
        }
        clock.advance(Duration::from_nanos(9));
        assert_eq!(ticker.try_recv(), Some(Duration::from_nanos(5)));
        assert_eq!(ticker.try_recv(), None);
        Ok(())
    }

    #[test]
    fn async_system_wait_uses_tokios_time_driver() -> Result<(), Box<dyn Error>> {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()?;
        runtime.block_on(async {
            let timer = Arc::new(Timer::new(i64::MAX));
            let source = Arc::clone(&timer);
            let task = tokio::spawn(async move { source.recv_async().await });
            tokio::task::yield_now().await;
            assert!(timer.reset(1_000_000));
            let _ = tokio::time::timeout(Duration::from_secs(2), task).await??;
            assert_eq!(timer.try_recv(), None);
            Ok(())
        })
    }
}
