// Record conversions of run-time values under the gc compiler.
package main

import (
	"flag"
	"fmt"
	"math"
	"math/rand/v2"
	"runtime"
)

//go:noinline
func convert(x float64) (int64, uint64) { return int64(x), uint64(x) }

func main() {
	target := flag.String("target", "amd64", "required Go compiler architecture")
	extra := flag.Uint("extra", 0, "additional deterministic bit patterns")
	flag.Parse()
	if (*target != "amd64" && *target != "arm64") || runtime.GOARCH != *target || runtime.Compiler != "gc" {
		panic("run the gc oracle on the requested amd64 or arm64 target")
	}
	seen := map[uint64]bool{}
	fmt.Println("bits\tint64\tuint64")
	emit := func(bits uint64) {
		if seen[bits] {
			return
		}
		seen[bits] = true
		i, u := convert(math.Float64frombits(bits))
		fmt.Printf("%016x\t%d\t%d\n", bits, i, u)
	}
	for _, x := range []float64{0, 0.5, 1, 1.75, 1 << 31, 1 << 32, 1 << 52, 1 << 53, 1 << 62, 1 << 63, 1 << 64, math.MaxFloat64} {
		for _, sign := range []float64{1, -1} {
			v := sign * x
			emit(math.Float64bits(v))
			emit(math.Float64bits(math.Nextafter(v, math.Inf(-1))))
			emit(math.Float64bits(math.Nextafter(v, math.Inf(1))))
		}
	}
	for _, b := range []uint64{0x7ff0000000000001, 0xfff0000000000001, 0x7ff8000000000001, 0xfff8000000000001} {
		emit(b)
	}
	prng := rand.New(rand.NewPCG(1, 26))
	for range *extra {
		emit(prng.Uint64())
	}
}
