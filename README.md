# go-compat-rs

Rust libraries for programs that need to reproduce specific Go behavior.
The crates work without a Go runtime or an FFI boundary. The Go programs
in [conformance](conformance) record reference results for the Rust tests.

| Crate | Use it for | Reference |
| --- | --- | --- |
| [`go-compat-json`](crates/json) | Scanning JSON, preserving duplicate fields and number spellings, and matching Go's encoded bytes | Go 1.26.10 `encoding/json` with `GOEXPERIMENT=nojsonv2` |
| [`go-compat-gc`](crates/gc) | Matching compiled float64 conversions to int64 and uint64, including out-of-range values | Go 1.26.10 gc on amd64 (`v1`) and arm64 (`v8.0`) |
| [`go-compat-strconv`](crates/strconv) | Parsing booleans and fixed-width integers with Go error text and overflow behavior | Go 1.26.10 `strconv.ParseBool`, `strconv.ParseInt`, `ParseUint` and `Atoi` |
| [`go-compat-strings`](crates/strings) | Preserving arbitrary bytes, quoting strings, and applying Go Unicode categories and case mappings | Go 1.26.10, Unicode 15.0.0 |
| [`go-compat-big`](crates/big) | Parsing integer literals with inferred or decimal bases and an optional significant digit limit | Go 1.26.10 `math/big.Int.SetString` |
| [`go-compat-binary`](crates/binary) | Reading and writing 64-bit varints with Go's byte counts and overflow handling | Go 1.26.10 `encoding/binary` |
| [`go-compat-base64`](crates/base64) | Decoding padded and raw standard and URL base64, including strict mode, partial results and byte offsets | Go 1.26.10 `encoding/base64` |
| [`go-compat-hex`](crates/hex) | Validating hex bytes or decoding with a partial result and Go's first error | Go 1.26.10 `encoding/hex` |
| [`go-compat-net`](crates/net) | Splitting a host and port into borrowed text or raw bytes with Go diagnostics | Go 1.26.10 `net.SplitHostPort` |
| [`go-compat-url`](crates/url) | Escaping path segments and query components and decoding them into raw bytes | Go 1.26.10 `net/url` |
| [`go-compat-time`](crates/time) | Parsing durations and RFC 3339 timestamps, formatting UTC instants and quoting time errors | Go 1.26.10 `time.ParseDuration`, `time.Parse`, `time.Time.Format` and `String` |
| [`go-compat-sync`](crates/sync) | Waiting for groups of tasks, running an initializer once, and signaling a condition | Go 1.26.10 `sync.WaitGroup`, `Once` and `Cond` |
| [`go-compat-channel`](crates/channel) | Rendezvous, bounded queues, explicit close and selection across different value types | Go 1.26.10 channels and `select` |
| [`go-compat-context`](crates/context) | Propagating cancellation, deadlines and causes through a tree | Go 1.26.10 `context` |
| [`go-compat-timer`](crates/timer) | Resetting timers and tickers and receiving scheduled timestamps | Go 1.26.10 `time` with `asynctimerchan=0` |

The four concurrency crates use `std`. All other crates support `no_std`.
JSON, strings, time formatting, URL encoding,
base64 and hex decoding, arbitrary precision integers and formatting `strconv` errors
need `alloc`. The compiler, binary, net, base64 and hex crates have no runtime dependencies.
The workspace targets Rust 1.88 or newer and is available as a Git dependency.

## Try it in a Rust project

Add only the crates you use to `Cargo.toml`. This example pins a tested
revision. Keep the same revision for all `go-compat-*` dependencies so
that shared types come from a single copy of each crate.

```toml
[dependencies]
go-compat-json = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
```

Save the following as `src/main.rs` and run `cargo run`. Building a
consumer requires Rust and Cargo. The reference generators use Go.

```rust
fn main() -> Result<(), String> {
    let input = br#"{"z":1,"a":"<","z":2.0}"#;
    let output = go_compat_json::normalize(input)?;
    assert_eq!(output, r#"{"a":"\u003c","z":2}"#);
    Ok(())
}
```

## Port concurrent code

Use a [`WaitGroup`](crates/sync/src/lib.rs) to join work started on
Rust threads. Register a `task()` guard **before** starting each thread
and move it into the worker. Dropping it signals completion, even when
the worker unwinds. `Once` records completion after a panic. `Cond::wait`
takes a `LockGuard` and returns with the same lock held.

A [`Channel`](crates/channel/src/lib.rs) of capacity zero needs a matching
peer. `Channel::nil()` disables a case. Keep an explicit owner of `close()`
because dropping a handle leaves the channel open. Receive returns `None`
once a closed buffer drains. Invalid sends and closes return errors.
[`Select`](crates/channel/src/select.rs) chooses among ready cases in
random order. The order of individual thread wakeups can differ from Go.

[`Context`](crates/context/src/lib.rs) propagates the first cancellation
cause. Cancel derived contexts when their work ends to release timers.
[`Timer` and `Ticker`](crates/timer/src/lib.rs) use signed nanosecond
delays. Their timestamps are relative to a monotonic clock. A
`ManualClock` lets tests advance time without sleeping.

Blocking APIs work on ordinary Rust threads. Each concurrency crate
offers a `tokio` feature for async waits. When racing a receive
against cancellation, use `Select::start` and await `Pending::ready`.
`Pending::cancel` returns any result committed before cancellation.
Dropping a future after a match can discard that result.

Enable the `channel` feature on `go-compat-context` and import
`SelectContextExt` to put `.done(&ctx, ...)` in the same selection as
your sends and receives. The [threaded worker](crates/context/examples/worker.rs)
uses all four crates. To try it in your own Rust project, add these
entries under `[dependencies]`, copy the worker to `src/main.rs` and
run `cargo run`.

```toml
go-compat-channel = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
go-compat-context = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9", features = ["channel"] }
go-compat-sync = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
go-compat-timer = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
```

The ticker schedules three jobs. Each send waits for the worker to take
the job. Cancellation then releases the worker from its next receive,
and the task guard signals completion. See the
[Tokio version](crates/context/README.md#run-a-worker-on-tokio)
for the same handoff on a single runtime thread.

From this repository, run the threaded example directly.

```sh
cargo run --locked -p go-compat-context --features channel --example worker
```

## Parse query values with Go rules

This standalone example combines three crates. Add them under
`[dependencies]` in a Rust 2024 project and run the example as `src/main.rs`.

```toml
go-compat-strconv = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
go-compat-time = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
go-compat-url = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
```

```rust
fn main() -> Result<(), String> {
    use go_compat_strconv::{parse_bool, parse_uint};
    use go_compat_time::parse_rfc3339_nano;
    use go_compat_url::query_unescape;

    let enabled = query_unescape(b"%54").map_err(|e| e.to_string())?;
    assert_eq!(parse_bool(&enabled), Ok(true));
    assert!(parse_bool(b"tRuE").is_err());

    let count = query_unescape(b"0x_2a").map_err(|e| e.to_string())?;
    assert_eq!(parse_uint(&count, 0, 64), Ok(42));

    let timestamp = query_unescape(b"1970-01-01T1:00:00,125%2B01:00")
        .map_err(|e| e.to_string())?;
    assert_eq!(parse_rfc3339_nano(&timestamp), Some((0, 125_000_000)));

    // A literal plus in a query is a space. The offset must use %2B.
    let other = query_unescape(b"1970-01-01T1:00:00,125+01:00")
        .map_err(|e| e.to_string())?;
    assert_eq!(parse_rfc3339_nano(&other), None);
    Ok(())
}
```

The first value decodes to `T`, one of the twelve boolean spellings
accepted by Go. A mixed-case value such as `tRuE` fails.

Use the base specified by the protocol. Here base zero accepts a Go
hex literal with an underscore. A decimal field should use base ten.

## Choose the representation before decoding

A protocol that forwards the input verbatim can use `decode::parse` and
its byte spans. A program that decodes into Go's `any` and re-encodes it
can use `normalize`. That path converts numbers to binary64, keeps the
last value of each duplicate key, sorts the keys and applies Go escaping.
Typed integers beyond 53 bits can lose precision on this path.

For raw Go string bytes, `encode_string` writes one replacement escape
per invalid byte. To find a single document in a stream, `decode::first_value`
returns its span. The [JSON comparison guide](conformance/json/README.md)
covers field matching, byte slices, syntax errors and number formatting.

Enable the optional `structs` feature to project JSON into a fixed schema.
`structure::read` applies Go's field matching, pointer and slice updates,
quoted numbers, and error ordering. A `Type::TextMethod` callback can
interpret a field whose Go unmarshaler first reads a fresh string.
The [struct comparison](conformance/json/structs) shows the supported
methods and how to regenerate both sets of examples.

## Decode base64

Select the alphabet and padding that the protocol requires. Go JSON
byte strings use `go_compat_base64::STD`. All four examples below decode
to the bytes `fb ff`.

| Go encoding | Rust decoder in `go_compat_base64` | Alphabet | Padding | Input |
| --- | --- | --- | --- | --- |
| `StdEncoding` | `STD` | Standard | Yes | `+/8=` |
| `RawStdEncoding` | `RAW_STD` | Standard | No | `+/8` |
| `URLEncoding` | `URL` | URL-safe | Yes | `-_8=` |
| `RawURLEncoding` | `RAW_URL` | URL-safe | No | `-_8` |

Call `strict()` on any decoder to reject nonzero unused bits. All modes
ignore CR and LF and count them toward error offsets. Use `validate` to
check input without allocation. On failure, `decode` returns both the
offset and the decoded prefix. The [Go examples](conformance/base64)
cover all eight combinations.

## Handle malformed hex

Use `go_compat_hex::validate` to check a byte slice and get its decoded
length without allocating. Use `decode` when a caller needs the prefix
decoded before an error. The [hex comparison](conformance/hex) checks
Go's diagnostics for every possible trailing byte.

## Split a host and port

`go_compat_net::split_host_port` separates `[::1%lo0]:http` into
`::1%lo0` and `http`. The [byte API](conformance/net) also accepts
arbitrary bytes and preserves the exact Go error text. Both functions
borrow the input. Hostname resolution and port validation belong to the
caller.

## Read binary varints

`uvarint` and `varint` consume one value from a slice. The Go slice
functions accept non-minimal encodings. A caller requiring canonical
bytes can compare the returned length with `encoded_uvarint_len` or
`encoded_varint_len`. Short destinations return `BufferTooSmall` before
any writes. The [varint comparison](conformance/binary) covers signed
limits and the distinction between incomplete and overflowing inputs.

`read_uvarint` and `read_varint` consume a byte at a time from a reader.
A tenth continuation byte signals overflow immediately and leaves the
next byte available. The [reader comparison](conformance/binary/stream)
checks read counts, partial results, and EOF handling.

## Parse integer literals

For fixed-width integer fields, use `go_compat_strconv::parse_int` and
`parse_uint` with the base and bit size of the Go field. Base zero accepts
Go integer prefixes and underscores. An explicit base must be in 2 through
36. Use `atoi` with the Go target's `IntSize`. A
[conversion error](conformance/strconv) preserves the
input and the numeric value returned alongside it. For example, reading
`256x` as an unsigned 8-bit field returns a range error and 255 because
Go stops at the first overflowing digit.

For arbitrary precision, choose `Base::Auto` to accept Go literal prefixes and separators or
`Base::Ten` for decimal text. `parse_bounded` checks the whole syntax
and limits how many significant digits reach the integer conversion.
Leading zeroes do not count. The [Go comparison](conformance/big)
exercises both grammars.

## Preserve arbitrary bytes

Go strings can contain invalid UTF-8. Call `from_go_bytes` when a Rust API
requires a string and `to_go_bytes` to recover the original bytes. For
Go-style string literals, `quote_bytes` accepts a byte slice directly.
`uppercase_bytes` applies simple uppercase directly to raw bytes.
`trim_space_bytes` returns a borrowed slice with leading and trailing Go
whitespace removed, preserving any invalid UTF-8 inside. The string crate
compares its trimming, classification, folding, uppercase and print behavior with Go in CI.

Use `go_compat_strings::is_letter`, `is_digit` and `is_space` on Rust
characters to match Go's Unicode 15.0.0 classifications. `is_letter` uses
the Unicode Letter category in place of Rust's `char::is_alphabetic`.
`is_digit` uses the decimal digit category in place of `char::is_numeric`.

Add the string crate under `[dependencies]`. This example trims two kinds
of Unicode space and preserves the invalid byte inside the field.

```toml
go-compat-strings = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
```

```rust
fn main() {
    use go_compat_strings::{from_go_bytes, is_digit, is_letter, to_go_bytes, trim_space_bytes};

    // A non-breaking space on the left and an ideographic space on the right.
    let field = trim_space_bytes(b"\xc2\xa0x\xff\xe3\x80\x80");
    assert_eq!(field, b"x\xff");
    let text = from_go_bytes(field);
    assert_eq!(to_go_bytes(&text).as_ref(), field);

    assert!(is_letter('東'));
    assert!(is_digit('٩'));
    assert!(!is_letter('Ⅳ'));
    assert!(!is_digit('½'));
}
```

## Escape one URL component

Use `go_compat_url::path_escape` for one path segment and `query_escape`
for a query key or value. In a query, a space becomes `+` and a plus sign
becomes `%2B`. In a path, the same space becomes `%20` and the plus sign
stays literal. Both decoders preserve arbitrary bytes and borrow unchanged
input. A malformed escape returns the first offending bytes.
The [URL comparison](conformance/url) covers every possible escaped byte.

## Work with Go timestamps

`go_compat_time::parse_rfc3339_nano` returns Unix seconds and nanoseconds.
It accepts the extra forms Go's layout parser recognizes, such as one-digit
hours and decimal commas. `format_rfc3339_nano` normalizes the fraction
and emits UTC. `parse_fixed_nanos` and `format_fixed_nanos` handle a
zone-free UTC layout with exactly nine decimal places. The
[time comparisons](conformance/time) cover parsing, UTC display, calendar
boundaries and durations.

For parser diagnostics, `go_compat_time::quote_parse_input` reproduces
the byte quoting used by `time.ParseError`. For example, it writes
`é` as `"\xc3\xa9"`. The ordinary `go_compat_strings::quote_bytes`
function follows `strconv.Quote` and writes `"é"`.

## Choose the compiler target explicitly

Choose the module that matches the Go program you need to reproduce.
Both modules run on any supported Rust target. They model run-time
conversions. Go constant evaluation follows separate rules.

Add the compiler crate under `[dependencies]` to run both conversions
on the same machine.

```toml
go-compat-gc = { git = "https://github.com/iqlusioninc/go-compat-rs", rev = "446e720e55e5c950daef665c153f01e9ab5405b9" }
```

```rust
fn main() {
    use go_compat_gc::{amd64, arm64};

    assert_eq!(amd64::f64_to_u64(-1.0), u64::MAX);
    assert_eq!(arm64::f64_to_u64(-1.0), 0);
    assert_eq!(amd64::f64_to_i64(f64::INFINITY), i64::MIN);
    assert_eq!(arm64::f64_to_i64(f64::INFINITY), i64::MAX);
}
```

The [compiler comparisons](conformance/gc) cover both targets at the
signed and unsigned limits, infinities, NaNs and subnormal inputs.

## Verify the implementations

`cargo test --workspace --all-features --locked` runs the fixture comparisons once the Rust
dependencies are available. On amd64, `bash conformance/check.sh` also
runs the pinned Go toolchain and checks the amd64 and portable fixtures.
A separate arm64 job regenerates the arm64 compiler results. Neither job
overwrites the checked-in files.

CI runs the concurrency tests with and without Tokio. The
[channels](conformance/channel), [contexts](conformance/context),
[synchronization](conformance/sync) and [timers](conformance/timer)
comparisons use `testing/synctest` to control blocked goroutines and
advance virtual time for repeatable outcomes.

CI also compiles all features of the `no_std` crates for bare-metal ARM.
To repeat that check with Rust 1.88, run the following commands.

```sh
rustup target add thumbv7em-none-eabi --toolchain 1.88.0
cargo +1.88.0 check --locked --workspace --lib --all-features \
  --exclude go-compat-channel --exclude go-compat-context \
  --exclude go-compat-sync --exclude go-compat-timer \
  --target thumbv7em-none-eabi
```

For a larger deterministic compiler comparison, run these commands from
the repository root on amd64.

```sh
mkdir -p target
GOWORK=off GOAMD64=v1 GOTOOLCHAIN=go1.26.10 go run conformance/gc/main.go -extra 250000 > target/gc.tsv
GO_COMPAT_GC_CASES="$PWD/target/gc.tsv" cargo test --locked -p go-compat-gc
```

Licensed under Apache-2.0 or MIT, at your option. See [NOTICE](NOTICE)
for the projects these implementations came from.
