# go-compat-hex

A dependency-free `no_std + alloc` decoder for Go's
`encoding/hex.DecodeString`. It preserves error precedence, the partial
decoded prefix, and Go's byte-specific diagnostics. Use `validate` to check
hex input and find its decoded length without allocating. Pass raw Go
string bytes to both APIs.

Length restrictions, prefixes, and error wrapping belong to the caller.
See [NOTICE](NOTICE) for source attribution.
