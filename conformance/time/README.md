# Time comparisons

Run `bash conformance/time/check.sh` from the workspace root with 64-bit
Go 1.26.10. It compares the checked-in files without modifying them.

## Parser diagnostics

`main.go` records `time.ParseError.Error` with a fixed message and a
variable input. Rows marked `Q` contain the input and complete message
in hex. Go's time package escapes non-ASCII bytes individually and leaves
DEL intact. The fixtures cover every byte, valid multi-byte characters,
a literal replacement character and malformed UTF-8.

## UTC timestamps

`utc/main.go` checks the UTC results of `time.Unix`, `Time.Format` and
`Time.String`, including normalized negative fractions and the unsigned
absolute-time boundary. The two parse columns record the instant returned
by `time.Parse` or a dash on error. The fixed layout has nine bytes of
fractional precision. Go's integer parser accepts an initial plus sign
or negative zero there. RFC 3339 parsing only consumes decimal digits.

The comparison targets calendar years on 64-bit Go. It preserves the
instant after applying a numeric offset. It discards zone names and
monotonic readings. The formatters follow `Time.Format` even for years
outside the four-digit range that `Time.MarshalJSON` enforces.

For every date in a 400-year Gregorian cycle and byte mutations of valid
inputs, run the extended check from the workspace root.

```sh
mkdir -p target
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/time/utc/main.go -extended > target/utc.tsv
GO_COMPAT_UTC_CASES="$PWD/target/utc.tsv" cargo test --locked -p go-compat-time --test utc
```

## Durations

Regenerate the duration fixture with the pinned toolchain.

```sh
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/time/main.go > crates/time/tests/fixtures/go.tsv
```

The parse inputs come from Go 1.26.10 `src/time/time_test.go`'s
`parseDurationTests` and `parseDurationErrorTests` tables (around lines
945-1070), plus raw invalid UTF-8, malformed and signed-sum boundary cases.
The formatter values come from `durationTests` and its negative mirror cases
(around lines 614-638). Input and error bytes are hex encoded. Output is
compared byte-for-byte by the Rust integration test.

The parser, formatter, and source test vectors are from the Go Authors'
BSD-licensed standard library. The byte API covers Go strings that are not
valid UTF-8. The `&str` API delegates to it without changing valid UTF-8
results.
