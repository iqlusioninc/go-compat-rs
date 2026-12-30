# go-compat-time

`go-compat-time` is a `no_std` plus `alloc` implementation of Go 1.26.10's
`time.ParseDuration` and `time.Duration.String` behavior.

Durations are signed nanosecond counts.

- `parse_duration(&str) -> Result<i64, String>` returns nanoseconds and Go's parser error text.
- `parse_duration_bytes(&[u8]) -> Result<i64, String>` also accepts invalid UTF-8 bytes, as Go strings do.
- `go_duration_string(i128) -> String` formats a signed nanosecond count after clamping to Go's `i64` duration range.

Timestamp and protobuf duration conversions remain in their application SDKs.

The implementation is adapted from the Go Authors' standard library
`src/time/format.go` (`ParseDuration`, `leadingInt`, `leadingFraction`, and
`quote`) and `src/time/time.go` (`Duration.String`, `fmtFrac`, `fmtInt`) at
Go 1.26.10. The Rust implementation also draws on the existing
cosmos-sdk-rs and Celestia duration code, as recorded in `NOTICE`; the full
Go license is in `LICENSE-GO`.
