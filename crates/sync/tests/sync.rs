//! Compare synchronized observations with Go and exercise Rust ownership.
use std::error::Error;
use std::fmt::Write as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::Duration;

use go_compat_sync::{Cond, Lock, Once, WaitGroup, WaitGroupError};

const LIMIT: Duration = Duration::from_secs(5);

#[test]
fn matches_go() -> Result<(), Box<dyn Error>> {
    let mut trace = String::new();
    let group = WaitGroup::new();
    let completed = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<(), Box<dyn Error>> {
        for generation in 0..2 {
            for _ in 0..2 {
                let registration = group.task()?;
                let count = &completed;
                scope.spawn(move || {
                    count.fetch_add(1, Ordering::Relaxed);
                    drop(registration);
                });
            }
            group.wait();
            let total = completed.load(Ordering::Relaxed);
            writeln!(trace, "waitgroup\tgeneration-{generation}\t{total}")?;
        }
        Ok(())
    })?;

    let once = Once::new();
    let calls = AtomicUsize::new(0);
    let result = std::panic::catch_unwind(|| {
        once.call_once(|| {
            calls.fetch_add(1, Ordering::Relaxed);
            std::panic::resume_unwind(Box::new("initializer failure"));
        });
    });
    assert!(result.is_err());
    once.call_once(|| {
        calls.fetch_add(1, Ordering::Relaxed);
    });
    writeln!(trace, "once\tpanic-publication\t{}", calls.into_inner())?;
    observe_notifications(&mut trace)?;
    assert_eq!(trace, include_str!("fixtures/go.tsv"));
    Ok(())
}

fn observe_notifications(trace: &mut String) -> Result<(), Box<dyn Error>> {
    let condition = Arc::new(Cond::new());
    let count = Arc::new(Lock::new(0));
    let (ready_tx, ready_rx) = mpsc::channel();
    let (woken_tx, woken_rx) = mpsc::channel();
    let mut workers = Vec::new();
    condition.signal();
    for _ in 0..3 {
        let condition = Arc::clone(&condition);
        let count = Arc::clone(&count);
        let ready = ready_tx.clone();
        let woken = woken_tx.clone();
        workers.push(thread::spawn(move || {
            let guard = count.lock();
            assert!(ready.send(()).is_ok());
            let mut guard = condition.wait(guard);
            *guard += 1;
            assert!(woken.send(()).is_ok());
        }));
    }
    drop(ready_tx);
    drop(woken_tx);
    for _ in 0..3 {
        ready_rx.recv_timeout(LIMIT)?;
    }
    // The last worker only releases count after registering its ticket.
    writeln!(trace, "cond\tearly-signal\t{}", *count.lock())?;
    condition.signal();
    woken_rx.recv_timeout(LIMIT)?;
    writeln!(trace, "cond\tsignal\t{}", *count.lock())?;
    condition.broadcast();
    woken_rx.recv_timeout(LIMIT)?;
    woken_rx.recv_timeout(LIMIT)?;
    writeln!(trace, "cond\tbroadcast\t{}", *count.lock())?;
    for worker in workers {
        worker.join().map_err(|_| "condition waiter panicked")?;
    }
    Ok(())
}

#[test]
fn wait_group_guards_cannot_be_consumed_by_manual_done() -> Result<(), WaitGroupError> {
    let (group, task) = WaitGroup::with_task();
    assert_eq!(group.done(), Err(WaitGroupError::TaskGuardOutstanding));
    group.add(1)?;
    assert_eq!(group.add(-2), Err(WaitGroupError::TaskGuardOutstanding));
    group.done()?;
    assert_eq!(group.done(), Err(WaitGroupError::TaskGuardOutstanding));
    drop(task);
    group.wait();
    assert_eq!(group.done(), Err(WaitGroupError::NegativeCount));
    Ok(())
}

#[test]
fn wait_group_enforces_go_counter_limit_without_mutation() -> Result<(), WaitGroupError> {
    let group = WaitGroup::new();
    group.add(i32::MAX as isize)?;
    assert_eq!(group.add(1), Err(WaitGroupError::CounterOverflow));
    assert!(matches!(group.task(), Err(WaitGroupError::CounterOverflow)));
    assert_eq!(group.add(isize::MIN), Err(WaitGroupError::NegativeCount));
    group.add(-(i32::MAX as isize))?;
    group.wait();
    Ok(())
}

#[test]
fn wait_group_task_counts_down_while_unwinding() -> Result<(), WaitGroupError> {
    let group = WaitGroup::new();
    let registration = group.task()?;
    let result = std::panic::catch_unwind(move || {
        let _task = registration;
        std::panic::resume_unwind(Box::new("worker failure"));
    });
    assert!(result.is_err());
    group.wait();
    Ok(())
}

#[test]
fn once_waiters_observe_initializer_publication() -> Result<(), Box<dyn Error>> {
    let once = Once::new();
    let published = AtomicUsize::new(0);
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    thread::scope(|scope| -> Result<(), Box<dyn Error>> {
        let first_once = &once;
        let first_published = &published;
        scope.spawn(move || {
            first_once.call_once(|| {
                assert!(started_tx.send(()).is_ok());
                assert!(release_rx.recv_timeout(LIMIT).is_ok());
                first_published.store(42, Ordering::Relaxed);
            });
        });
        started_rx.recv_timeout(LIMIT)?;
        let second = scope.spawn(|| {
            once.call_once(|| published.store(99, Ordering::Relaxed));
            published.load(Ordering::Relaxed)
        });
        release_tx.send(())?;
        assert_eq!(second.join().map_err(|_| "waiting thread panicked")?, 42);
        Ok(())
    })
}
