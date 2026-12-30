# go-compat-strconv

A `no_std` implementation of `strconv.ParseInt` and
`strconv.ParseUint`, plus `Atoi` for explicit 32-bit and 64-bit Go
targets. Use a base in 2 through 36 for a specific radix or zero for
Go literals with optional prefixes and digit separators.
A zero bit size uses the Go amd64 default of 64 bits.

The parser reads raw Go string bytes. Errors retain the operation,
input, classification, and numeric value that Go returns with the error.
Diagnostic formatting uses the shared Go string quoting rules. Numeric
parsing and error construction do not allocate.

See [NOTICE](NOTICE) for source attribution.
