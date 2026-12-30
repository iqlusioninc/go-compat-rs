# Go fixed-width integer fixtures

The fixture captures Go 1.26.10 amd64 `strconv.ParseInt`,
`strconv.ParseUint`, and `strconv.Atoi` results. It records original
bytes in hex, the numeric value returned even on error, the error class,
and the exact diagnostic. The documented equivalence with
`ParseInt(input, 10, 32)` supplies explicitly sized 32-bit `Atoi`
cases on the amd64 oracle host.

From the repository root, regenerate the capture with the pinned
Go toolchain.

```sh
GOTOOLCHAIN=go1.26.10 GOARCH=amd64 go run conformance/strconv/main.go > crates/strconv/tests/fixtures/integers.tsv
```

Run the optional boundary comparison for all 64 widths and 35 explicit bases with the following
commands. It covers signed and unsigned cutoffs, signs and trailing junk.

```sh
mkdir -p target
GOWORK=off GOTOOLCHAIN=go1.26.10 go run conformance/strconv/main.go -all-widths > target/widths.tsv
GO_COMPAT_STRCONV_CASES="$PWD/target/widths.tsv" cargo test --locked -p go-compat-strconv
```

On Linux amd64 machines with 32-bit executable support, verify the
32-bit `Atoi` cases against a real Go 386 executable.

```sh
mkdir -p target
GOWORK=off CGO_ENABLED=0 GOTOOLCHAIN=go1.26.10 GOARCH=386 go run conformance/strconv/main.go -native-atoi > target/atoi32.tsv
awk '$1 == "Atoi" && $2 == 32' crates/strconv/tests/fixtures/integers.tsv | cmp - target/atoi32.tsv
```
