# Synchronization comparisons

The Go reference runs in `testing/synctest`. It measures completion
counts after reusing a wait group and a `sync.Once` whose initializer
panicked. It also measures how many condition waiters have returned
after an early signal, a signal with three waiters and a broadcast.
`synctest.Wait` lets runnable workers settle between observations.

Compare the results from the workspace root.

```sh
GOWORK=off GOTOOLCHAIN=go1.26.10 go test -count=1 -v conformance/sync/main_test.go \
  | sed -n $'s/^sync-fixture\t//p' | cmp - crates/sync/tests/fixtures/go.tsv
cargo test --locked -p go-compat-sync
```

In Rust, a worker announces itself while holding the shared lock.
Reacquiring that lock after the last announcement establishes that
all workers registered before the signal. A separate check inspects
the condition's queue to verify how many tickets each operation grants.
