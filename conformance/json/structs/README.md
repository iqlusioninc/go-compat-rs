# Fixed-schema decoding

Go 1.26.10 and the standard library's `encoding/json` generate both
captures. The first uses ordinary Go fields, pointers, slices, quoted
integers, and raw messages. The second uses two `UnmarshalJSON` methods,
one that decodes a fresh string and one that decodes a fresh slice.
The captures project nil slices as empty lists, raw messages as base64,
and method values as the fields exposed to the caller.

From the workspace root, regenerate the fixtures with the pinned
toolchain.

```sh
GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2 go run conformance/json/structs/main.go > crates/json/tests/fixtures/structs.tsv
GOTOOLCHAIN=go1.26.10 GOEXPERIMENT=nojsonv2 go run conformance/json/structs/main.go --methods > crates/json/tests/fixtures/struct-methods.tsv
```

The ordinary struct fixtures adapt
`iqlusioninc/cosmos-sdk-rs/conformance/json/structs`.
