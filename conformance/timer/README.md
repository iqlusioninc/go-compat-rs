# Timer comparisons

`main_test.go` runs timer and ticker scenarios with Go 1.26.10 and
`GODEBUG=asynctimerchan=0`. The `testing/synctest` clock advances at
`time.Sleep` calls and gives exact scheduled timestamps.

Each row records an operation, a signed nanosecond argument and an
observation. Times measure elapsed nanoseconds from the start of each
scenario. `-` indicates an empty receive or an operation with no return
value. Invalid ticker periods are reported as `invalid`, matching the
Rust crate's typed error to Go's panic.

The fixture covers overdue unread timers, stop and reset return values,
nonpositive timer delays, the maximum duration, ticker coalescing,
preservation of phase through missed periods, and stopping and resetting
a ticker with a pending tick. The Rust test replays each scenario on
`ManualClock`.

Regenerate the fixture from the workspace root.

```bash
set -o pipefail
GOWORK=off GOTOOLCHAIN=go1.26.10 GODEBUG=asynctimerchan=0 \
    go test -count=1 -v conformance/timer/main_test.go \
    | sed -n $'s/^timer-fixture\t//p' > crates/timer/tests/fixtures/go.tsv
```
