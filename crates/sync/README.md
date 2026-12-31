# go-compat-sync

Use `WaitGroup::task` to register work before spawning a thread or task.
Move the guard into the worker. Dropping it completes its registration,
including during unwinding. `wait` blocks the calling thread until all
work is done. The optional `tokio` feature adds `wait_async().await`
for use on an executor. Start a new generation after all waits have
finished or been canceled. Canceling a wait leaves the work count intact.
An unwinding panic in an executor waker is contained so that other
waiters still receive their notification.

For manual accounting, use `add` and `done`. Invalid changes return a
`WaitGroupError` and leave the counter intact. A manual decrement can
only consume counts from manual increments.

`Once::call_once` lets the first caller run the initializer. If that
caller panics, it unwinds and subsequent callers see the operation as
complete. Calling back into the same `Once` from its initializer blocks.

`Cond::wait` registers a waiter, releases the supplied `LockGuard`
and reacquires the original lock before returning. A signal wakes one
registered waiter. An early signal is lost. A broadcast wakes all
current waiters. Check the protected predicate in a loop because a
different thread can modify it before the waiter gets the lock back.

See the [Go comparison](../../conformance/sync) for reference cases.
