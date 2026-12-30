# Go time duration vectors

Run from the workspace root with Go 1.26.10:

```sh
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/time/main.go > crates/time/tests/fixtures/go.tsv
```

The parse inputs come from Go 1.26.10 `src/time/time_test.go`'s
`parseDurationTests` and `parseDurationErrorTests` tables (around lines
945-1070), plus raw invalid UTF-8, malformed and signed-sum boundary cases.
The formatter values come from `durationTests` and its negative mirror cases
(around lines 614-638). Input and error bytes are hex encoded; output is
compared byte-for-byte by the Rust integration test.

The parser, formatter, and source test vectors are from the Go Authors'
BSD-licensed standard library. The byte API covers Go strings that are not
valid UTF-8; the `&str` API delegates to it without changing valid UTF-8
results.

`check.sh` reruns the generator and compares it with the fixture without
modifying the file.
