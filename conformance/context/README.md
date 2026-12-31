# Go context comparisons

The reference test describes deadline, Done, Err, and Cause for Go 1.26.10
contexts. It uses `testing/synctest` so the deadline cases advance a fake
clock. The Rust integration test builds equivalent cancellation trees and
compares these observations with the checked-in fixture.

```sh
set -o pipefail
GOWORK=off GOTOOLCHAIN=go1.26.10 go test -count=1 -v conformance/context/main_test.go \
  | sed -n 's/^context-fixture\t//p' \
  | cmp - crates/context/tests/fixtures/go.tsv
```
