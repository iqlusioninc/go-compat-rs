#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../.."
export GOWORK=off GOTOOLCHAIN=go1.26.10 GOMAXPROCS=2
go run conformance/time/main.go | cmp - crates/time/tests/fixtures/go.tsv
go run conformance/time/utc/main.go | cmp - crates/time/tests/fixtures/utc.tsv
