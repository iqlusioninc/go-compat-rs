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
`Select::new().recv(&jobs, Ok).done(&ctx, Err).wait()` returns a job or a
cancellation error. Each context lazily creates a private channel for this
operation. Cancellation closes it and releases all interested selections.

Run the [worker example](examples/worker.rs) with all four concurrency crates.

```sh
cargo run --locked -p go-compat-context --features channel --example worker
```
