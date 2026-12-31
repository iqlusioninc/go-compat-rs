# go-compat-context

Go-style cancellation trees for Rust. Create roots with
`Context::background()` or `Context::todo()`. Derive children with
`with_cancel`, `with_deadline`, or `with_timeout`. A cancellation propagates
to descendants and preserves each context's first `err()` and `cause()`.
`with_cancel_cause`, `with_deadline_cause`, and `with_timeout_cause` provide
custom causes. `without_cancel` detaches a context from inherited
cancellation and deadlines.

`done()` returns a clonable handle for cancellable contexts. Its `wait()`
method blocks until cancellation. Enable the `tokio` feature for
`wait_async()` on `Done` and `Context`. Background, TODO and detached
contexts return `None` from `done()`. Calling `wait()` or `wait_async()`
on them waits forever, just like a receive on a nil channel.

Deadlines use Rust's monotonic `Instant` and a shared thread.
Dropping a cancel handle leaves the context active. Call `cancel()` to
end it early. Dropping the last handle to a branch releases its deadline
registration when there are no descendants left to observe it.
Async wakers and cause destructors should return promptly. The crate
contains waker panics and panics from discarding a scheduled cause, and
the deadline thread continues after an unwinding panic. Other cause
destructor panics can propagate on the thread that drops the cause.

## Select a message or cancellation

Enable the `channel` feature and import `go_compat_context::SelectContextExt`.
`Select::new().recv(&jobs, Ok).done(&ctx, Err).wait()` returns `Ok(Some(job))`
for a message, `Ok(None)` for a drained closed channel, or `Err(reason)`
for cancellation. Each context lazily creates a private channel for this
operation. Cancellation closes it and releases all interested selections.

Run the [worker example](examples/worker.rs) with all four concurrency crates.

```sh
cargo run --locked -p go-compat-context --features channel --example worker
```

## Run a worker on Tokio

Add the following entries under `[dependencies]` in a Rust 2024 project.
Keep the same revision across all four crates so the context extension
and the worker use the same `Select` type.

```toml
go-compat-channel = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9", features = ["tokio"] }
go-compat-context = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9", features = ["channel", "tokio"] }
go-compat-sync = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9", features = ["tokio"] }
go-compat-timer = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9", features = ["tokio"] }
tokio = { version = "1.52", features = ["macros", "rt", "time"] }
```

Save this as `src/main.rs` and run `cargo run`. Registering the task
before spawning the worker ensures the wait group counts it even if
the worker has yet to run.

```rust
use go_compat_channel::{Channel, Select};
use go_compat_context::{Context, SelectContextExt};
use go_compat_sync::WaitGroup;
use go_compat_timer::Ticker;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (ctx, stop) = Context::background().with_cancel();
    let (group, task) = WaitGroup::with_task();
    let ticks = Ticker::new(1_000_000)?;
    let jobs = Channel::new(0);
    let input = jobs.clone();

    let worker = tokio::spawn(async move {
        let _task = task;
        let mut count = 0;
        while let Some(stamp) = Select::new()
            .recv(&input, std::convert::identity)
            .done(&ctx, |_| None)
            .wait_async()
            .await
        {
            println!("scheduled at {stamp:?}");
            count += 1;
        }
        count
    });

    for _ in 0..3 {
        jobs.send_async(ticks.recv_async().await).await?;
    }
    ticks.stop();
    stop.cancel();
    group.wait_async().await;
    assert_eq!(worker.await?, 3);
    Ok(())
}
```

The queue has zero capacity. Each successful send pairs with a receive,
so cancellation after the third send cannot discard that job.
A buffered queue can still contain jobs when cancellation wins. To
finish all buffered jobs, close the queue and receive until `None`
before canceling the context.
