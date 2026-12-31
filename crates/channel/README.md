# go-compat-channel

A `Channel<T>` is a clonable handle to a typed FIFO. Use `Channel::new(0)`
for a rendezvous and `Channel::new(n)` for a queue of at most `n` values.
`Channel::nil()` is permanently disabled, including in selections.

Call `close()` explicitly. Any clone can close the channel, and dropping
a clone leaves the channel open. Buffered values drain before `recv`
returns `None`. Invalid closes and sends return errors. An unsuccessful
send returns its input.

`Select` takes send and receive cases with potentially different payload
types and a single result type. `try_wait` supplies a default branch.
`wait_timeout` bounds the time available for parking. Ready cases are
examined in a fresh random order. Each selection commits at most once,
even with repeated cases on the same channel.

With `tokio`, use `send_async`, `recv_async` or `Select::wait_async`.
When racing cancellation, register with `Select::start` and await
`Pending::ready` by mutable reference. If cancellation wins, call
`Pending::cancel`. It returns `Some(result)` when a peer has already
completed the operation. Dropping a matched future alone loses the
result. Callbacks run on the collecting thread outside channel locks.
Custom executor wakers run on the thread performing the operation.
A panic there can propagate after the transfer has already committed.

See the [Go comparison](../../conformance/channel) for trace inputs
and supported operations.
