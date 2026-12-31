# go-compat-timer

Channel-style timers and tickers with the default timer behavior of Go
1.26.10. Pass durations as signed nanoseconds, including values returned
by `go_compat_time::parse_duration`. Receives return the scheduled
monotonic timestamp as `std::time::Duration`.

| Go | Rust |
| --- | --- |
| `time.NewTimer(d)` | `Timer::new(d)` |
| `time.NewTicker(d)` | `Ticker::new(d)?` |
| `<-t.C` | `t.recv()` |
| `select` with a receive and `default` | `t.try_recv()` |
| `t.Stop()` and `t.Reset(d)` | `t.stop()` and `t.reset(d)` |

A timer with a nonpositive delay is immediately ready. Creating or
resetting a ticker with a nonpositive period returns `InvalidPeriod`.
Stopping or resetting discards any unread event from the old schedule,
including events whose deadlines already passed. A ticker coalesces
missed ticks into the earliest unread timestamp and resumes on its
original cadence. A reset starts a new cadence from the current time.

Blocking receives use the caller's thread. With the `tokio` feature,
`recv_async().await` uses the Tokio time driver for system deadlines and
can be used alongside `recv` and `try_recv` on the same timer. The system
clock progresses with real monotonic time. Use `ManualClock` with paused
Tokio runtimes and advance it explicitly. Its elapsed time spans zero
through `std::time::Duration::MAX`, a wider range than Go's signed
nanosecond count.

See the [Go comparison](../../conformance/timer) for the differential
fixture and its generator.
