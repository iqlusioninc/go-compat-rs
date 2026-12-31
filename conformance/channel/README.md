# Channel comparisons

Generate the traces without modifying the checked-in results.

```sh
GOWORK=off GOTOOLCHAIN=go1.26.10 go test -count=1 -v conformance/channel/main_test.go \
  | sed -n $'s/^channel-fixture\t//p' | cmp - crates/channel/tests/fixtures/go.tsv
cargo test --locked -p go-compat-channel --all-features
```

Each trace starts with a fresh channel. Capacity `-1` denotes a nil
channel. `s` tries to send the operation's zero-based index, `r` tries
to receive, and `c` closes the channel. The fixture records the outcome
and `len` after every operation. It includes all three-operation traces
and longer sequences that fill buffers, close them and drain them.
For panicking sends or closes the Rust tests compare the error text with
the recovered Go panic. A rendezvous exchanges an integer and a string
through unbuffered channels with disabled nil cases.

`testing/synctest.Wait` establishes when a goroutine is blocked. Four
additional traces check FIFO refill with two parked senders, closing
a full channel with a pending send, closing an unbuffered channel with
both directions in one select, and releasing multiple receivers on close.
The mixed case records the pinned Go runtime's wakeup behavior for an
already parked selection. An initially closed channel can select either
direction.

The Rust tests also exercise waiting and cancellation with both threads
and Tokio. They assert that exactly one eligible operation commits and
that losing registrations are withdrawn. Reproducing Go's random sequence
or scheduler order is outside the comparison.
