# Go URL component fixtures

The fixture records Go 1.26.10 `net/url` results for path and query
escaping and unescaping. Input, unescaped results, and the malformed
escape's raw bytes are recorded as hex. The escaped results are ASCII. A dash in the final column means success.
It covers every single input byte, every decoded percent byte, plus
signs, mixed-case hex, and malformed escapes.

From the repository root, regenerate with Go 1.26.10.

```sh
GOTOOLCHAIN=go1.26.10 go run conformance/url/main.go > crates/url/tests/fixtures/components.tsv
```

To compare all 65,536 possible two-byte suffixes of a percent escape,
run the extended test.

```sh
mkdir -p target
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/url/main.go -all-escapes > target/url.tsv
GO_COMPAT_URL_CASES="$PWD/target/url.tsv" cargo test --locked -p go-compat-url
```
