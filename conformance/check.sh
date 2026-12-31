#!/usr/bin/env bash
# Compare without overwriting any checked-in references.
set -euo pipefail
cd "$(dirname "$0")/.."
export GOWORK=off GOEXPERIMENT=nojsonv2 GOAMD64=v1 GOMAXPROCS=2
export GOTOOLCHAIN=go1.26.10
test "$(go env GOARCH)" = amd64
test "$(go env GOVERSION)" = "$GOTOOLCHAIN"
go run conformance/base64/main.go | cmp - crates/base64/tests/fixtures/decode.tsv
go run conformance/big/main.go | cmp - crates/big/tests/fixtures/set-string.tsv
go run conformance/binary/main.go | cmp - crates/binary/tests/fixtures/varint.tsv
go run conformance/binary/stream/main.go | cmp - crates/binary/tests/fixtures/read-varint.tsv
# synctest supplies a private virtual clock. Pick Go 1.23+ timer semantics
# explicitly even when the caller has set GODEBUG for an older application.
for package in channel context sync timer; do
    prefix="$package-fixture"$'\t'
    GODEBUG=asynctimerchan=0 go test -count=1 -v "conformance/$package/main_test.go" \
        | sed -n "s/^$prefix//p" \
        | cmp - "crates/$package/tests/fixtures/go.tsv"
done
go run conformance/gc/main.go | cmp - crates/gc/tests/fixtures/amd64.tsv
go run conformance/hex/main.go | cmp - crates/hex/tests/fixtures/decode.tsv
go run conformance/net/main.go | cmp - crates/net/tests/fixtures/host-port.tsv
go run conformance/strconv/main.go | cmp - crates/strconv/tests/fixtures/integers.tsv
go run conformance/strconv/main.go -bool | cmp - crates/strconv/tests/fixtures/booleans.tsv
go run conformance/strings/main.go | cmp - crates/strings/tests/fixtures/go.tsv
go run conformance/strings/main.go --trimspace | cmp - crates/strings/tests/fixtures/trimspace.tsv
go run conformance/strings/main.go --space-runes | cmp - crates/strings/tests/fixtures/space-runes.tsv
go run conformance/strings/main.go --category-tables | cmp - crates/strings/src/categories.rs
go run conformance/strings/main.go --category-runes | cmp - crates/strings/tests/fixtures/category-runes.tsv
go run conformance/strings/main.go --tables | cmp - crates/strings/src/fold.rs
go run conformance/strings/main.go --upper-table | cmp - crates/strings/src/upper.rs
go run conformance/strings/main.go --upper-runes | cmp - crates/strings/tests/fixtures/upper-runes.tsv
bash conformance/time/check.sh
go run conformance/json/main.go | cmp - crates/json/tests/fixtures/go.tsv
for topic in bytes fields float normalize scan; do
    go run "conformance/json/$topic/main.go" | cmp - "crates/json/tests/fixtures/$topic.tsv"
done
go run conformance/json/structs/main.go | cmp - crates/json/tests/fixtures/structs.tsv
go run conformance/json/structs/main.go --methods | cmp - crates/json/tests/fixtures/struct-methods.tsv
go run conformance/url/main.go | cmp - crates/url/tests/fixtures/components.tsv
