# go-compat-binary

Go `encoding/binary` 64-bit slice varints in a dependency-free `no_std`
crate. Decoding returns the leading value and its byte count, incomplete
input, or overflow with Go's reported byte count. Signed values use Go's
zigzag representation. Non-minimal encodings are accepted.

Encoding writes the canonical form. The Rust API reports an undersized
buffer before modifying it. Go's `PutVarint` and `PutUvarint` panic on
an undersized buffer and may have written some bytes.

See [NOTICE](NOTICE) for source attribution.
