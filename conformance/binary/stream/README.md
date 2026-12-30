# Go streamed varints

Go 1.26.10 `binary.ReadUvarint` and `binary.ReadVarint` decode the same
input from independent counting byte readers. The columns record input
hex, how the reader signals its end, each partial or final value, error,
consumed bytes, and total read calls. The reader returns a poison byte
alongside errors to verify that it does not affect a partial value.

From the repository root, regenerate with Go 1.26.10.

```sh
GOTOOLCHAIN=go1.26.10 go run conformance/binary/stream/main.go > crates/binary/tests/fixtures/read-varint.tsv
```
