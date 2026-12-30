# go-compat-gc

Some Go programs depend on how a particular compiler and architecture
convert out-of-range floating-point values to integers. Select the
module that matches the original Go executable. Both modules are portable
Rust and need neither an allocator nor a Go runtime.

```rust
use go_compat_gc::{amd64, arm64};

assert_eq!(amd64::f64_to_u64(-1.0), u64::MAX);
assert_eq!(arm64::f64_to_u64(-1.0), 0);
assert_eq!(amd64::f64_to_i64(f64::NAN), i64::MIN);
assert_eq!(arm64::f64_to_i64(f64::NAN), 0);
```

The comparison covers run-time `float64` conversions to `int64` and
`uint64` with Go 1.26.10 gc. It uses `GOAMD64=v1` and `GOARM64=v8.0`.
Go constant expressions have different conversion rules. See the
[comparison program and fixtures](../../conformance/gc) for the exact
inputs and how to test an additional compiler build.
