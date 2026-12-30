# go-compat-json

Reproduce selected Go 1.26.10 `encoding/json` behavior in Rust with
`no_std` and `alloc`. Reference results use `GOEXPERIMENT=nojsonv2`.

| Goal | API |
| --- | --- |
| Keep the order, duplicate fields and original number tokens | `decode::parse` |
| Find the first complete JSON value in a buffer | `decode::first_value` |
| Decode and re-encode through the equivalent of Go's `any` | `normalize` |
| Encode arbitrary bytes as a quoted Go JSON string | `encode_string` |
| Decode with explicit field and number types | `structure::read` with the `structs` feature |

A value decoded through `any` uses binary64 for numbers. The same
input can therefore produce different bytes from a typed integer field.

```rust
let text = go_compat_json::normalize(br#"{"count":9007199254740993}"#)?;
assert_eq!(text, r#"{"count":9007199254740992}"#);
```

Enable the `structs` feature when a protocol defines the integer width.
A quoted value can then be decoded without the intermediate float.

```rust
use go_compat_json::structure::{read, Struct, Type};

const EVENT: Type = Type::Struct(&Struct {
    name: "counter.Event",
    fields: &[("count", Type::QuotedUint64)],
});
let event = read(br#"{"COUNT":"9007199254740993"}"#, &EVENT)
    .map_err(|err| err.into_text())?;
assert_eq!(event["count"].as_u64(), Some(9_007_199_254_740_993));
```

See the [comparison guide](../../conformance/json) for supported fields,
error ordering, numeric conversion and Go test programs.
