// Generate vectors with Go 1.26.10's standard library time package.
package main

import (
	"encoding/hex"
	"fmt"
	"runtime"
	"time"
)

func main() {
	if runtime.Version() != "go1.26.10" {
		panic("duration vectors require Go 1.26.10")
	}
	emitParse := func(input []byte) {
		duration, err := time.ParseDuration(string(input))
		if err != nil {
			fmt.Printf("P\t%s\tE\t%s\n", hex.EncodeToString(input), hex.EncodeToString([]byte(err.Error())))
			return
		}
		fmt.Printf("P\t%s\tO\t%d\n", hex.EncodeToString(input), int64(duration))
	}
	parseInputs := []string{
		"0", "5s", "30s", "1478s", "-5s", "+5s", "-0", "+0",
		"5.0s", "5.6s", "5.s", ".5s", "1.0s", "1.00s", "1.004s", "1.0040s", "100.00100s",
		"10ns", "11us", "12µs", "12μs", "13ms", "14s", "15m", "16h",
		"3h30m", "10.5s4m", "-2m3.4s", "1h2m3s4ms5us6ns", "39h9m14.425s", "1mµs",
		"52763797000ns", "0.3333333333333333333h", "9007199254740993ns",
		"9223372036854775807ns", "9223372036854775.807us", "9223372036s854ms775us807ns",
		"-9223372036854775808ns", "-9223372036854775.808us", "-9223372036s854ms775us808ns",
		"-2562047h47m16.854775808s", "0.100000000000000000000h", "0.830103483285477580700h",
		"9223372036854775806ns1ns", "9223372036854775806ns2ns",
		"-9223372036854775807ns1ns", "-9223372036854775808ns1ns",
		"", "3", "-", "s", ".", "-.", ".s", "+.s", "1d", "1sec", "1second", "1S",
		"1µ", "1μ", "1é", "1💥", "\uFFFD", "\uFFFD hello \uFFFD world",
		"9223372036854775810ns", "9223372036854775808ns", "-9223372036854775809ns",
		"9223372036854776us", "3000000h", "9223372036854775.808us", "9223372036854ms775us808ns",
	}
	for _, input := range parseInputs {
		emitParse([]byte(input))
	}
	for _, input := range [][]byte{
		{0x85, 0x85},
		{0xff, 0xff},
		[]byte("hello \xff\xff world"),
		{0x00},
		{'1', 0xff, 's'},
		{'1', '\n', 's'},
		{'1', '"', 'n', 's'},
		{'1', '\\', 'n', 's'},
	} {
		emitParse(input)
	}

	stringValues := []time.Duration{
		0,
		1 * time.Nanosecond,
		1100 * time.Nanosecond,
		2200 * time.Microsecond,
		3300 * time.Millisecond,
		4*time.Minute + 5*time.Second,
		4*time.Minute + 5*time.Second + 1*time.Millisecond,
		5*time.Hour + 6*time.Minute + 7001*time.Millisecond,
		8*time.Minute + 1*time.Nanosecond,
		time.Duration(1<<63 - 1),
		time.Duration(-1 << 63),
	}
	for _, duration := range stringValues {
		fmt.Printf("S\t%d\t%s\n", int64(duration), hex.EncodeToString([]byte(duration.String())))
		if duration > 0 {
			negative := -duration
			fmt.Printf("S\t%d\t%s\n", int64(negative), hex.EncodeToString([]byte(negative.String())))
		}
	}

	// ParseError.Error exposes time's own byte quoting. Exercise both
	// single bytes and complete UTF-8, including a literal replacement rune.
	emitError := func(value string) {
		err := &time.ParseError{Value: value, Message: ": day out of range"}
		fmt.Printf("Q\t%x\t%x\n", value, err.Error())
	}
	for i := 0; i < 256; i++ {
		emitError(string([]byte{byte(i)}))
	}
	for _, value := range []string{"", "年", "é", "�", "🎉", "bad\x80\xff", "<>&", "ab\\\"c"} {
		emitError(value)
	}
}
