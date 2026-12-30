# go-compat-url

Go `net/url` component escaping in a `no_std + alloc` crate. The path
and query functions accept raw bytes and borrow unchanged input. Escaping
returns ASCII text. Unescaping returns raw bytes, including invalid UTF-8.
A typed error borrows the first malformed escape and formats Go's diagnostic
using go-compat-strings.

URL parsing, authority and zone validation, and request-level error
handling belong to callers. See [NOTICE](NOTICE) for source attribution.
