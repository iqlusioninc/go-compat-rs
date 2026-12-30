# Go host and port fixtures

The fixture records Go 1.26.10 `net.SplitHostPort` for ordinary inputs,
malformed delimiters, and arbitrary string bytes. Original inputs, split
parts, and full errors are in hex so invalid UTF-8 and control bytes are
preserved. The plain reason column is Go's `net.AddrError.Err`.

From the workspace root, regenerate with Go 1.26.10.

```sh
GOTOOLCHAIN=go1.26.10 go run conformance/net/main.go > crates/net/tests/fixtures/host-port.tsv
```

An optional comparison covers all sequences of zero to seven bytes
over the two brackets, a colon, a letter, a digit and one invalid UTF-8 byte.

```sh
mkdir -p target
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/net/main.go -all > target/net.tsv
GO_COMPAT_NET_CASES="$PWD/target/net.tsv" cargo test --locked -p go-compat-net
```
