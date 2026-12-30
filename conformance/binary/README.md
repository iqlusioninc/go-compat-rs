# Go slice varint vectors

The Go 1.26.10 standard library supplies expected values, read counts,
and encoded bytes. A `read` row gives the input hex followed by the
unsigned value/count and signed value/count. A `putu` or `puti`
row gives the decimal input and encoded hex.

From the workspace root, regenerate the capture with Go 1.26.10.

```sh
GOTOOLCHAIN=go1.26.10 go run conformance/binary/main.go > crates/binary/tests/fixtures/varint.tsv
```
