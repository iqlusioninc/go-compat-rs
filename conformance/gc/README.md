# Go compiler conversion comparisons

The reference program passes run-time float64 values to a function
compiled with inlining disabled. Each row contains the original IEEE 754
bits and the signed and unsigned 64-bit results. The oracle checks its
architecture to keep the two reference files distinct. CI runs it on
both architectures and the Rust tests read both files on any CPU.

On a machine with the corresponding architecture, run the matching command.

```sh
export GOWORK=off GOTOOLCHAIN=go1.26.10
GOAMD64=v1 go run conformance/gc/main.go -target amd64 | cmp - crates/gc/tests/fixtures/amd64.tsv
GOARM64=v8.0 go run conformance/gc/main.go -target arm64 | cmp - crates/gc/tests/fixtures/arm64.tsv
```

To compare more inputs on an amd64 Linux machine with QEMU user-mode
emulation, run the following from the workspace root.

```sh
mkdir -p target
export GOWORK=off GOTOOLCHAIN=go1.26.10
GOAMD64=v1 go run conformance/gc/main.go -extra 250000 > target/amd64.tsv
CGO_ENABLED=0 GOARCH=arm64 GOARM64=v8.0 go build -o target/oracle-arm64 conformance/gc/main.go
qemu-aarch64 target/oracle-arm64 -target arm64 -extra 250000 > target/arm64.tsv
GO_COMPAT_GC_CASES="$PWD/target/amd64.tsv" GO_COMPAT_GC_ARM64_CASES="$PWD/target/arm64.tsv" cargo test --locked -p go-compat-gc
```
