# go-compat-time

Parse and format selected Go 1.26.10 time layouts and durations with
`no_std` and `alloc`. UTC instants are Unix seconds and fractional
nanoseconds. The parser returns `None` for rejected timestamps.

```rust
use go_compat_time::{format_rfc3339_nano, parse_rfc3339_nano};

let input = b"1970-01-01T1:00:00,125%2B01:00";
let decoded = b"1970-01-01T1:00:00,125+01:00";
assert_eq!(parse_rfc3339_nano(input), None);
assert_eq!(parse_rfc3339_nano(decoded), Some((0, 125_000_000)));
assert_eq!(format_rfc3339_nano(0, -1), "1969-12-31T23:59:59.999999999Z");
```

| Go operation | Rust function |
| --- | --- |
| `time.Parse(time.RFC3339Nano, text)` | `parse_rfc3339_nano` |
| `t.UTC().Format(time.RFC3339Nano)` | `format_rfc3339_nano` |
| `t.UTC().Format(time.RFC3339)` | `format_rfc3339` |
| `t.UTC().String()` | `go_time_string` |
| Layout `2006-01-02T15:04:05.000000000` in UTC | `parse_fixed_nanos` and `format_fixed_nanos` |

The RFC 3339 parser matches Go's fallback layout parser, including comma
fractions, one-digit hours and long fractions truncated to nanoseconds.
Only the instant is returned. Formatting uses 64-bit Go calendar behavior.
Time-zone database lookups and application-specific wire validation stay
with the caller.

Durations are signed nanosecond counts. `parse_duration` accepts text and
`parse_duration_bytes` also accepts malformed UTF-8. Both return Go's
parser error text. `go_duration_string` clamps its wide input to the
signed 64-bit duration range before formatting.

See [Go comparisons](../../conformance/time) for fixtures, the extended
400-year calendar test and regeneration instructions. [NOTICE](NOTICE)
lists sources, including the [Go license](LICENSE-GO).
