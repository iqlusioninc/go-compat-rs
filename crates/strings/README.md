# Go-compatible strings

This crate represents arbitrary Go string bytes inside valid Rust strings.
It supports UTF-8 checks, Unicode simple folding and Go string quoting.
The crate requires only core and alloc.

## Compatibility

`from_go_bytes` and `from_go_vec` construct the carrier. Use `canonical` for
ordinary Rust text and `to_go_bytes` to recover the exact bytes. The reserved
carrier characters U+10FF80 through U+10FFFF are part of the representation
and retain their original interpretation.

The fold, uppercase, print and character category tables come from the
Go 1.26.10 standard library and Unicode 15.0.0. See [NOTICE](NOTICE)
for sources and license information.

Use `is_letter`, `is_digit` and `is_space` to classify a single Rust `char`.
For example, the Devanagari digit `९` counts as a decimal digit while
the Roman numeral `Ⅷ` does not. These functions need no allocation.
The [Go generator](../../conformance/strings/main.go) enumerates the
predicates to build the Rust tables. Tests compare every scalar with
Go's original category tables and whitespace rules.

Use `quote_bytes` when you already have the raw bytes of the Go string.
Use `quote` with the encoded carrier. To compare two carriers without
case sensitivity, `equal_fold` reads the runes of each input in order.

`simple_upper` maps one Unicode code point. `uppercase_bytes` applies
Go's `strings.ToUpper` directly to arbitrary bytes and returns UTF-8.
For example, each invalid byte yields U+FFFD and `Straße` becomes
`STRAßE`. The `to_uppercase` function accepts and returns a carrier.

`trim_space_bytes` applies Go's `strings.TrimSpace` to raw bytes and returns
a borrowed subslice. Invalid UTF-8 bytes are preserved and act as non-space
runes, matching Go's one-byte `RuneError` decoding. `trim_space` applies the
same exact Unicode whitespace set to the lossless Go string carrier.
