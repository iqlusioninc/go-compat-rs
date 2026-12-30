// Record the exact Go JSON spelling for representative binary64 values.
package main

import (
	"bufio"
	"encoding/json"
	"flag"
	"fmt"
	"math"
	"math/rand"
	"os"
)

func main() {
	extra := flag.Int("extra", 0, "additional deterministic binary64 bit patterns")
	flag.Parse()
	out := bufio.NewWriter(os.Stdout)
	emit := func(value float64) {
		encoded, err := json.Marshal(value)
		if err != nil {
			if !math.IsNaN(value) && !math.IsInf(value, 0) {
				panic(err)
			}
			encoded = []byte("-")
		}
		fmt.Fprintf(out, "%016x\t%s\n", math.Float64bits(value), encoded)
	}
	// Include the neighbors on each side of the exponent switches,
	// shortest-decimal ties, integer rounding, subnormals and signed zero.
	for _, f := range []float64{
		0, math.SmallestNonzeroFloat64, 0x1p-1022, 1e-300,
		1e-8, 1e-7, 1e-6, 1e-5, 1e-4, 0.1, 1, 1.25,
		1344988459144.15625, 1e15, 1000000000000000.25,
		1 << 53, 1e16, 1e17, 1e18, 1798466402152643800, 1e19, 1e20, 1e21, 1e22,
		1e300, math.MaxFloat64,
	} {
		for _, v := range []float64{math.Nextafter(f, math.Inf(-1)), f, math.Nextafter(f, math.Inf(1))} {
			emit(v)
			emit(-v)
		}
	}
	emit(math.NaN())
	rng := rand.New(rand.NewSource(1))
	for i := 0; i < *extra; i++ {
		emit(math.Float64frombits(rng.Uint64()))
	}
	if err := out.Flush(); err != nil {
		panic(err)
	}
}
