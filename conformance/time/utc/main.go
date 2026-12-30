// Compare UTC formatting and parsing with the Go standard library.
package main

import (
	"bufio"
	"encoding/hex"
	"flag"
	"fmt"
	"math"
	"os"
	"runtime"
	"strconv"
	"time"
)

const fixed = "2006-01-02T15:04:05.000000000"

func main() {
	extended := flag.Bool("extended", false, "also check a full Gregorian cycle and byte mutations")
	flag.Parse()
	if runtime.Version() != "go1.26.10" || strconv.IntSize != 64 {
		panic("UTC vectors require 64-bit Go 1.26.10")
	}
	w := bufio.NewWriter(os.Stdout)
	defer w.Flush()
	format := func(sec int64, ns int32) {
		t := time.Unix(sec, int64(ns)).UTC()
		fmt.Fprintf(w, "F\t%d\t%d\t%s\t%s\t%s\t%s\n", sec, ns, t.Format(time.RFC3339),
			t.Format(time.RFC3339Nano), t.Format(fixed), t.String())
	}
	result := func(layout, s string) string {
		t, err := time.Parse(layout, s)
		if err != nil {
			return "-"
		}
		return fmt.Sprintf("%d/%d", t.Unix(), t.Nanosecond())
	}
	parse := func(s string) {
		fmt.Fprintf(w, "P\t%s\t%s\t%s\n", hex.EncodeToString([]byte(s)), result(time.RFC3339Nano, s), result(fixed, s))
	}
	for _, pair := range [][2]int64{
		{math.MinInt64, -1}, {math.MinInt64, 0}, {math.MinInt64, math.MaxInt32},
		{-9223372028741760001, 0}, {-9223372028741760000, 0}, {-9223372028741759999, 0},
		{-62167219201, 0}, {-62167219200, 1}, {-62135596800, 0},
		{-2203891200, 123000000}, {-86400, -1}, {-1, 999999999}, {0, -1}, {0, 0},
		{0, 1}, {0, 1000000}, {0, 123456780}, {0, 1000000000}, {0, math.MinInt32},
		{951782400, 500000000}, {1709251199, 999999999}, {253402300799, 999999999},
		{253402300800, 0}, {math.MaxInt64, 999999999}, {math.MaxInt64, 1000000000},
	} {
		format(pair[0], int32(pair[1]))
	}
	for _, s := range []string{
		"", "Z", "0000-01-01T00:00:00Z", "0000-02-29T0:00:00+24:60",
		"0001-01-01T00:00:00Z", "1969-12-31T23:59:59.999999999Z",
		"1970-01-01T00:00:00+00:00", "2000-02-29T1:02:03,123456789987-07:30",
		"9999-12-31T23:59:59.1-24:60", "1900-02-29T00:00:00Z",
		"2024-02-30T00:00:00Z", "2001-04-31T00:00:00Z", "2024-0\xff-01T00:00:00Z",
		"10000-01-01T00:00:00Z", "2000-11-05t12:03:00z", "2000-01-01T12:00:60Z",
	} {
		parse(s)
	}
	for _, tail := range []string{
		"Z", "z", "Z\x00", ".Z", ",Z", ".0Z", ",9Z", ".12Z", ".1234Z", ".001200000Z",
		".1234567890123456789Z", ".1.2Z", ".123456789\xffZ",
		"+00:00", "+23:59", "-24:60", "+23:60", "+24:00", "+25:00", "-00:61", "-0:01", "+0100",
		"", ".000000000", ".00000000", ",100000000", ".1000000000", ".10000000x",
		".+23456789", ",+00000001", ".-00000000", ".-00000001", ".+00000001Z",
	} {
		parse("2004-02-29T3:04:05" + tail)
	}
	seeds := []string{"2024-02-29T23:59:59.123456789Z", "0000-01-01T0:00:00,1+12:30", "2001-12-31T13:14:15.123456789"}
	for _, seed := range seeds {
		parse(seed)
	}
	if !*extended {
		return
	}
	// Every civil date in a 400-year leap cycle, spanning year zero.
	start := time.Date(-100, 3, 1, 0, 0, 0, 0, time.UTC)
	for i := 0; i < 146097; i++ {
		s := start.AddDate(0, 0, i).Unix() + int64((i*5657)%86400)
		ns := int32(i * 5351)
		format(s, ns)
		t := time.Unix(s, int64(ns)).UTC()
		parse(t.Format(time.RFC3339Nano))
		parse(t.Format(fixed))
	}
	for _, seed := range seeds {
		for i := 0; i < len(seed); i++ {
			parse(seed[:i])
			parse(seed[:i] + seed[i+1:])
			for b := 0; b < 256; b++ {
				parse(seed[:i] + string([]byte{byte(b)}) + seed[i+1:])
			}
		}
	}
}
