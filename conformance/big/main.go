// Run with Go 1.26.10 to regenerate set-string.tsv.
package main

import (
	"flag"
	"fmt"
	"math/big"
	"strings"
)

type testCase struct {
	base  int
	input string
	limit int
}

func main() {
	all := flag.Bool("all", false, "also compare short literals over a mixed alphabet")
	flag.Parse()
	cases := []testCase{
		{0, "", 3},
		{0, "-", 3},
		{0, " 1", 3},
		{0, "1\n", 3},
		{0, "4\x005", 3},
		{0, "4\xff", 3},
		{0, "１２", 3},
		{0, "−2", 3},
		{0, "0", 0},
		{0, "-0", 0},
		{0, "-0b0_0", 0},
		{0, "1", 0},
		{0, "1_", 0},
		{0, "+234", 3},
		{0, "-1_000", 4},
		{0, "1_000", 3},
		{0, "1__000", 3},
		{0, "_1", 3},
		{0, "0_", 3},
		{0, "017", 2},
		{0, "0_7", 1},
		{0, "08", 0},
		{0, "0b101", 3},
		{0, "-0B001_010", 4},
		{0, "0b1002", 2},
		{0, "0o_777", 3},
		{0, "0O9", 3},
		{0, "0x1F", 2},
		{0, "0X_00aB", 2},
		{0, "0x100", 2},
		{0, "0x_1", 1},
		{0, "0x__1", 3},
		{0, "0x", 3},
		{0, "0x_", 3},
		{0, "0100_", 1},
		{0, "0b" + strings.Repeat("0", 360) + "1", 1},
		{0, "0x" + strings.Repeat("f", 330), 320},
		{10, "", 0},
		{10, "+", 3},
		{10, "+12", 2},
		{10, "-12", 1},
		{10, "007", 1},
		{10, "08", 1},
		{10, "-000", 0},
		{10, "0x1", 3},
		{10, "1_0", 3},
		{10, "1234a", 2},
		{10, "12.0", 2},
		{10, strings.Repeat("0", 360) + "123", 3},
		{10, strings.Repeat("8", 350), 320},
		{10, strings.Repeat("8", 350) + "_", 320},
	}
	fmt.Println("base\tinput_hex\tlimit\tset_string\tbounded")
	for _, tc := range cases {
		emit(tc)
	}
	if *all {
		enumerate("", 4)
	}
}

func enumerate(prefix string, remaining int) {
	if len(prefix) > 0 {
		for _, base := range []int{0, 10} {
			emit(testCase{base, prefix, 2})
		}
	}
	if remaining > 0 {
		for _, next := range "+-01_78bxoFa" {
			enumerate(prefix+string(next), remaining-1)
		}
	}
}

func emit(tc testCase) {
	unbounded, bounded := "syntax", "syntax"
	if value, ok := new(big.Int).SetString(tc.input, tc.base); ok {
		unbounded = value.String()
		bounded = unbounded
		if value.Sign() != 0 {
			digits := len(new(big.Int).Abs(value).Text(radix(tc.input, tc.base)))
			if digits > tc.limit {
				bounded = "too_long"
			}
		}
	}
	fmt.Printf("%d\t%x\t%d\t%s\t%s\n", tc.base, tc.input, tc.limit, unbounded, bounded)
}

// radix resolves the prefix of an already accepted input. It is called only
// for nonzero values, so an initial zero in auto mode always selects a prefix.
func radix(input string, base int) int {
	if base != 0 {
		return base
	}
	unsigned := strings.TrimLeft(input, "+-")
	if unsigned[0] != '0' {
		return 10
	}
	switch unsigned[1] {
	case 'b', 'B':
		return 2
	case 'x', 'X':
		return 16
	default:
		return 8
	}
}
