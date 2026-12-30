// Record boolean and integer strconv behavior with Go 1.26.10 on amd64.
package main

import (
	"errors"
	"flag"
	"fmt"
	"math/big"
	"strconv"
	"strings"
)

type integerCase struct {
	bits  int
	input string
}

func main() {
	all := flag.Bool("all-widths", false, "check boundaries across all valid bit sizes")
	native := flag.Bool("native-atoi", false, "only print Atoi rows for this target")
	boolean := flag.Bool("bool", false, "record ParseBool inputs and diagnostics")
	flag.Parse()
	if *native {
		atoiCases(true)
		return
	}
	fmt.Println("operation\tbit_size\tbase\tinput_hex\tvalue\tstatus\tdiagnostic")
	if *boolean {
		// Enumerate every casing, including invalid mixed-case spellings.
		for _, word := range []string{"false", "true"} {
			for mask := 0; mask < 1<<len(word); mask++ {
				input := []byte(word)
				for index := range input {
					if mask&(1<<index) != 0 {
						input[index] -= 'a' - 'A'
					}
				}
				boolCase(string(input))
			}
		}
		for value := 0; value <= 255; value++ {
			boolCase(string([]byte{byte(value)}))
		}
		for _, input := range []string{"", " true", "false ", "true\n", "01", "+1", "yes", "No", "ON", "off", "null", "０", "trüe", "t\x00", "\xc3", "False\xff"} {
			boolCase(input)
		}
		return
	}
	if *all {
		boundaries()
		return
	}
	for _, input := range []string{
		"", "+", "-", "0", "-0", "+0", "10", "007", "08", "0x11",
		"1_000", " 4", "4 ", "1.0", "1e3", "1x", "１", "−1",
		"\xff", "00\xff", "a\x00b", "\t\n\r", "x\"\\", "a\u00ad",
		"\U000f0000", "\xe2\x82", strings.Repeat("0", 64) + "5",
		"9223372036854775807", "9223372036854775808", "9223372036854775808x",
		"-9223372036854775808", "-9223372036854775809",
		"18446744073709551615", "18446744073709551615x",
		"18446744073709551616", "18446744073709551616x",
		"-184467440737095516160x",
	} {
		integers(10, integerCase{64, input})
	}
	for _, tc := range []integerCase{
		{0, "9223372036854775808"}, {0, "18446744073709551615"},
		{1, "0"}, {1, "1"}, {1, "-1"}, {1, "-2"}, {1, "-2x"}, {1, "2x"},
		{2, "2"}, {2, "2x"}, {2, "-3"}, {2, "-8x"},
		{8, "127"}, {8, "128"}, {8, "128x"}, {8, "-128"}, {8, "-129"},
		{8, "255"}, {8, "255x"}, {8, "256"}, {8, "256x"},
		{16, "32768"}, {16, "65535"}, {16, "65536x"},
		{32, "2147483647"}, {32, "2147483648"}, {32, "2147483648x"},
		{32, "-2147483648"}, {32, "-2147483649"},
		{32, "4294967295"}, {32, "4294967296x"},
		{63, "4611686018427387904"}, {63, "9223372036854775808x"},
		{-1, ""}, {-1, "+"}, {-1, "1"}, {65, "x"}, {65, "0"}, {65, "-1"},
	} {
		integers(10, tc)
	}
	for _, input := range []string{
		"0", "_", "_0", "0_", "0_7", "0_8", "0_00_1", "0__7", "000777", "009",
		"0b", "0x", "0o", "0X_", "0b_1", "0B10_01", "0b12", "0O7", "0o_7",
		"0x_Ff", "0xf_0", "0x__A", "0xA_", "0xg", "-0x80", "+0x80",
		"-077", "0x100_", "-0x1__00", "0_400x", "0_377x", "_256",
		"256_", "12_3", "12__3", "123_", "-0_", "+_9", "0z123",
	} {
		integers(0, integerCase{8, input})
	}
	for _, tc := range []struct {
		base, bits int
		input      string
	}{
		{1, 64, ""}, {1, -1, "-"}, {1, -1, "0"}, {-1, 64, "123"}, {37, 65, "4"},
		{16, 8, "0x10"}, {16, 8, "A_1"}, {16, 8, "FF"}, {16, 8, "-ff"},
		{2, 3, "101"}, {2, 3, "1001z"}, {8, 8, "0o1"}, {36, 64, "Zz"}, {36, 8, "0xff"},
		{0, 64, "0xFFFF_FFFF_FFFF_FFFF"}, {0, 64, "-0x8000_0000_0000_0000"},
	} {
		integers(tc.base, integerCase{tc.bits, tc.input})
	}
	atoiCases(false)
}

func boundaries() {
	for base := 2; base <= 36; base++ {
		for width := 1; width <= 64; width++ {
			for _, shift := range []int{width - 1, width} {
				cutoff := new(big.Int).Lsh(big.NewInt(1), uint(shift))
				for delta := int64(-1); delta <= 1; delta++ {
					digits := new(big.Int).Add(cutoff, big.NewInt(delta)).Text(base)
					for _, sign := range []string{"", "+", "-"} {
						for _, suffix := range []string{"", "x", "0x"} {
							integers(base, integerCase{width, sign + digits + suffix})
						}
					}
				}
			}
		}
	}
}

func atoiCases(nativeOnly bool) {
	for _, input := range []string{
		"", "+", "-", "0", "+123", "-0123", "123456789", "1234567890",
		"2147483647", "2147483648", "2147483648x", "-2147483648", "-2147483649",
		"4294967295x", "4294967296x", "9223372036854775808", "18446744073709551616x",
		"00\xff", "\t\n\r",
	} {
		atoi, err := strconv.Atoi(input)
		row("Atoi", 10, strconv.IntSize, input, strconv.Itoa(atoi), err)
		if nativeOnly {
			continue
		}

		// Atoi is documented as ParseInt with the target int size. Model
		// 32-bit int without requiring a 32-bit host in conformance CI.
		x, err := strconv.ParseInt(input, 10, 32)
		if num, ok := err.(*strconv.NumError); ok {
			copy := *num
			copy.Func = "Atoi"
			err = &copy
		}
		row("Atoi", 10, 32, input, strconv.FormatInt(x, 10), err)
	}
}

func integers(base int, tc integerCase) {
	u, err := strconv.ParseUint(tc.input, base, tc.bits)
	row("ParseUint", base, tc.bits, tc.input, strconv.FormatUint(u, 10), err)
	i, err := strconv.ParseInt(tc.input, base, tc.bits)
	row("ParseInt", base, tc.bits, tc.input, strconv.FormatInt(i, 10), err)
}

func boolCase(input string) {
	value, err := strconv.ParseBool(input)
	row("ParseBool", 0, 0, input, strconv.FormatBool(value), err)
}

func row(operation string, base, bits int, input, value string, err error) {
	status, diagnostic := "ok", "-"
	if err != nil {
		var num *strconv.NumError
		if !errors.As(err, &num) || num.Num != input || num.Func != operation {
			panic(err)
		}
		diagnostic = err.Error()
		switch num.Err {
		case strconv.ErrSyntax:
			status = "syntax"
		case strconv.ErrRange:
			status = "range"
		default:
			if num.Err.Error() == "invalid base "+strconv.Itoa(base) {
				status = "base"
				break
			}
			status = "bit_size"
			if num.Err.Error() != "invalid bit size "+strconv.Itoa(bits) {
				panic(err)
			}
		}
	}
	fmt.Printf("%s\t%d\t%d\t%x\t%s\t%s\t%s\n", operation, bits, base, input, value, status, diagnostic)
}
