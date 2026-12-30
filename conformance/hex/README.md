# Go hex fixtures

`decode.tsv` records Go 1.26.10 `encoding/hex.DecodeString` results.
The fixture includes the decoded prefix even when decoding fails. The
invalid byte and diagnostic are supplied by the standard library.
The generator also exercises each possible trailing byte after a
complete pair. A dash marks a successful row's error column.

From the workspace root, regenerate with the pinned Go toolchain.

```sh
GOTOOLCHAIN=go1.26.10 go run conformance/hex/main.go > crates/hex/tests/fixtures/decode.tsv
```
