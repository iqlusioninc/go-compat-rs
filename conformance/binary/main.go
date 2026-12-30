// Regenerate varint.tsv with Go 1.26.10.
package main

import (
	"encoding/binary"
	"encoding/hex"
	"fmt"
	"math"
	"strings"
)

func main() {
	for _, raw := range []string{
		"", "00", "01", "02", "7f", "8001", "ff01", "ff7f", "808001",
		"02ffff", "8000", "8100", "818000", "80808080808080808000",
		"80", "ff", "818080", strings.Repeat("80", 9),
		strings.Repeat("80", 10), strings.Repeat("80", 11),
		strings.Repeat("ff", 10), strings.Repeat("ff", 10) + "00",
		strings.Repeat("ff", 9) + "01", strings.Repeat("ff", 9) + "02",
		strings.Repeat("80", 9) + "01", strings.Repeat("80", 9) + "7f",
	} {
		input, err := hex.DecodeString(raw)
		if err != nil {
			panic(err)
		}
		u, nu := binary.Uvarint(input)
		i, ni := binary.Varint(input)
		fmt.Printf("read\t%s\t%d\t%d\t%d\t%d\n", raw, u, nu, i, ni)
	}

	var buf [binary.MaxVarintLen64]byte
	for _, u := range []uint64{
		0, 1, 127, 128, 255, 16383, 16384, math.MaxUint32,
		1 << 32, 1<<63 - 1, 1 << 63, math.MaxUint64,
	} {
		n := binary.PutUvarint(buf[:], u)
		fmt.Printf("putu\t%d\t%x\n", u, buf[:n])
	}
	for _, i := range []int64{
		math.MinInt64, math.MinInt64 + 1, -8193, -8192, -65, -64, -2, -1,
		0, 1, 2, 63, 64, 8191, 8192, math.MaxInt64 - 1, math.MaxInt64,
	} {
		n := binary.PutVarint(buf[:], i)
		fmt.Printf("puti\t%d\t%x\n", i, buf[:n])
	}
}
