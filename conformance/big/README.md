# Go integer parsing fixtures

`set-string.tsv` captures `math/big.Int.SetString` from Go 1.26.10 for bases 0
and 10. Each row records the base, input bytes in hex, significant digit limit,
and the unbounded and bounded results. Results are decimal values, `syntax`,
or `too_long`. The generator derives the bounded result by formatting a
successful Go value in the selected radix and counting digits. Zero has no
significant digits.

From the workspace root, regenerate with the pinned Go toolchain.

```sh
GOTOOLCHAIN=go1.26.10 go run conformance/big/main.go > crates/big/tests/fixtures/set-string.tsv
```

To compare all one-to-four character combinations of the sign, digit,
separator and prefix alphabet in the generator, run these commands.

~~~sh
mkdir -p target
GOTOOLCHAIN=go1.26.10 go run conformance/big/main.go -all > target/big.tsv
GO_COMPAT_BIG_CASES="$PWD/target/big.tsv" cargo test --locked -p go-compat-big
~~~
