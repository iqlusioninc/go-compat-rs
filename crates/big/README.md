# go-compat-big

Parse byte strings with Go's `math/big.Int.SetString` semantics for base 0
(`Base::Auto`) and base 10 (`Base::Ten`). This crate uses `no_std` with
`alloc` and returns `num_bigint::BigInt`.

`parse_go_big_int` accepts arbitrary precision. `parse_bounded` limits
conversion to a caller-supplied number of significant digits in the effective
radix. It scans the full valid input before reporting `ScanError::TooLong` so
that malformed input still produces `ScanError::Syntax`.

The scanner was adapted from [the Cosmos SDK Rust port's
`crates/math/src/parse.rs`](https://github.com/iqlusioninc/cosmos-sdk-rs/blob/3202c30b5e34c7cee8d828cb6495e21cbc4a76ad/crates/math/src/parse.rs).
The conformance generator calls the Go 1.26.10 standard library.
