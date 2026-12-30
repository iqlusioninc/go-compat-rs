# go-compat-net

An allocation-free `no_std` port of Go's `net.SplitHostPort`.
`split_host_port` borrows UTF-8 strings and `split_host_port_bytes`
borrows arbitrary Go string bytes. Errors contain the original address
and a typed reason. Use `AddrError::message_bytes` for the exact Go
diagnostic, including invalid UTF-8.

The splitter does not perform DNS lookups, validate IP addresses, or
require a numeric port. See [NOTICE](NOTICE) for source attribution.
