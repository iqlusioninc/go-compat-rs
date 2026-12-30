# Go JSON conformance

The generator uses the Go standard library. Each tab-separated row records the operation, input bytes and output bytes. The two byte fields use hex so malformed UTF-8 survives the round trip.

- The `quote` cases run `json.Marshal(string(input))`.
- The `escape` cases run `json.HTMLEscape` on pre-encoded JSON, retaining whitespace, number spelling and duplicate keys.
- The `compact` cases use Go's marshaling of a raw JSON message, including invalid UTF-8 preserved inside a string.

The target Go 1.26 encoder emits a separate `�` escape for each invalid byte of a Go string. With the JSON v2 experiment enabled, the same input produces a literal replacement character. The generator checks its encoder before producing any rows.

Run this from the repository root to regenerate the offline cases.

```sh
GOWORK=off GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2 go run conformance/json/main.go > crates/json/tests/fixtures/go.tsv
```

## Generic JSON numbers

The number generator marshals binary64 bit patterns with Go's
`encoding/json`. The fixture stores the input bits as hexadecimal
and the exact result, with a dash for a rejected non-finite number.
It covers signed zero, the smallest subnormal, integer precision,
shortest-decimal ties, the exponent boundaries and adjacent values.

~~~sh
GOWORK=off GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2 go run conformance/json/float/main.go > crates/json/tests/fixtures/float.tsv
cargo test --locked -p go-compat-json --test float
~~~

For a larger deterministic comparison, keep generated output in the
workspace target directory.

~~~sh
mkdir -p target
GOWORK=off GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2 go run conformance/json/float/main.go -extra 250000 > target/float.tsv
GO_COMPAT_JSON_FLOAT_CASES="$PWD/target/float.tsv" cargo test --locked -p go-compat-json --test float
~~~

## Document and streaming decoders

The `scan` generator compares `json.Unmarshal` and one `Decoder.Decode`
into `json.RawMessage`. This preserves an accepted number's literal even
if it would overflow a floating point field. Each tab-separated case holds
hexadecimal input, the whole-document result, the first-value result and
a decoded string when applicable. A result is `ok:` and the hex bytes of
the accepted value, or `err:` and Go's diagnostic. The string field uses
`+` and the hex bytes of a Go string, or `-` when the input is not a string.

~~~sh
export GOWORK=off GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2
go run conformance/json/scan/main.go > crates/json/tests/fixtures/scan.tsv
cargo test --locked -p go-compat-json --test scan
mkdir -p target
go run conformance/json/scan/main.go -extra 20000 > target/scan.tsv
GO_COMPAT_JSON_SCAN_CASES="$PWD/target/scan.tsv" cargo test --locked -p go-compat-json --test scan
~~~

The comparison checks both scanned spans and decoded trees, including
streams with adjacent numbers. The larger run checks all 256 bytes in selected token positions and
deterministic edits to a document with escapes, numbers and containers.

## Generic JSON normalization

The `normalize` generator decodes each document into a Go interface and
marshals it again. This is the number, string and duplicate key behavior
used when decoding into an interface. The input and result are hexadecimal.
A dash marks a rejected input, including an overflowing number hidden
under a duplicate key. The extended comparison puts decimal numbers and
unsigned integers in nested objects and checks normalization twice.

~~~sh
export GOWORK=off GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2
go run conformance/json/normalize/main.go > crates/json/tests/fixtures/normalize.tsv
cargo test --locked -p go-compat-json --test normalize
mkdir -p target
go run conformance/json/normalize/main.go -extra 25000 > target/normalize.tsv
GO_COMPAT_JSON_NORMALIZE_CASES="$PWD/target/normalize.tsv" cargo test --locked -p go-compat-json --test normalize
~~~

## Matching fields

The [field generator](fields/main.go) checks typed Go struct fields
separately from a generic map. It includes field names with overlapping
spellings and a key written using an escape. The extended cases enumerate
case variants of four tags, including long s and the Kelvin sign.

```sh
export GOEXPERIMENT=nojsonv2
go run conformance/json/fields/main.go > crates/json/tests/fixtures/fields.tsv
cargo test --locked -p go-compat-json --test fields
mkdir -p target
go run conformance/json/fields/main.go -all > target/fields.tsv
GO_COMPAT_JSON_FIELD_CASES="$PWD/target/fields.tsv" cargo test --locked -p go-compat-json --test fields
```

## Byte slices

`decode::bytes_value` follows `encoding/json` for a Go `[]byte`. The
fixture distinguishes nil and empty slices and keeps the byte offset
on malformed base64. The extended comparison enumerates every string
of up to seven characters over six representative symbols including
padding, newline and an invalid digit.

```sh
export GOEXPERIMENT=nojsonv2
go run conformance/json/bytes/main.go > crates/json/tests/fixtures/bytes.tsv
cargo test --locked -p go-compat-json --test bytes
go run conformance/json/bytes/main.go -exhaustive > target/bytes.tsv
GO_COMPAT_JSON_BYTES_CASES="$PWD/target/bytes.tsv" cargo test --locked -p go-compat-json --test bytes
```
