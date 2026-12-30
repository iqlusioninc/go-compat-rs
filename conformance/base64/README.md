# Go base64 fixtures

`decode.tsv` records Go 1.26.10 `Encoding.DecodeString` results for the
standard and URL encodings, padded and raw, with and without `Strict()`.
Each row gives the case name, Go encoding, strict flag, input hex,
decoded prefix hex and the original byte offset from `CorruptInputError`.
An empty hex field means zero bytes. A dash in the last field means success.

The prefix matters when a complete padded group precedes trailing data.
When the last group has nonzero unused bits, strict mode discards that
group and reports the padding error first. CR and LF still contribute
to the offset in both modes.

Regenerate from the workspace root with the pinned Go toolchain.

```sh
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/base64/main.go > crates/base64/tests/fixtures/decode.tsv
cargo test --locked -p go-compat-base64
```
