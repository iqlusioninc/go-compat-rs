# Go-compatible strings

This crate represents arbitrary Go string bytes inside valid Rust strings.
It supports UTF-8 checks, Unicode simple folding and Go string quoting.
The crate requires only core and alloc.

## Compatibility

`from_go_bytes` and `from_go_vec` construct the carrier. Use `canonical` for
ordinary Rust text and `to_go_bytes` to recover the exact bytes. The reserved
carrier characters U+10FF80 through U+10FFFF are part of the representation
and retain their original interpretation.

The fold and print tables are generated from the Go 1.26.10 standard library
and Unicode 15.0.0. See [NOTICE](NOTICE) for sources and license information.

Use `quote_bytes` when you already have the raw bytes of the Go string.
Use `quote` with the encoded carrier. To compare two carriers without
case sensitivity, `equal_fold` reads the runes of each input in order.
