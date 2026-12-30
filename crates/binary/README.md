# go-compat-binary

Go `encoding/binary` 64-bit varints in a dependency-free `no_std`
crate. Decoding returns the leading value and its byte count, incomplete
input, or overflow with Go's reported byte count. Signed values use Go's
zigzag representation. Non-minimal encodings are accepted.

For an appendable buffer, extend it with `uvarint_bytes` or `varint_bytes`.
Both iterators expose the exact byte length without allocating.

Encoding writes the canonical form. The Rust API reports an undersized
buffer before modifying it. Go's `PutVarint` and `PutUvarint` panic on
an undersized buffer and may have written some bytes.

See [NOTICE](NOTICE) for source attribution.

`read_uvarint` and `read_varint` take a synchronous byte reader and
preserve partial values on failure. They stop after the tenth byte even
if it continues. Use `UvarintDecoder` to feed
one byte at a time from an async source.
