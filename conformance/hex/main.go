// Regenerate decode.tsv with Go 1.26.10.
package main

import (
	"encoding/hex"
	"errors"
	"fmt"
)

func main() {
	fmt.Println("input_hex	decoded_prefix_hex	status	invalid_byte_hex	error")
	for _, input := range []string{
		"", "00", "fF", "001122aAbBccFF", "ABCDEF", "abc",
		"abcg", "0gA", "g0A", "00fg", "00gF", "00f",
		"00G", "00é", "00\xff", "00\x00", "0xFF", "AA\nFF",
		" 12", "Ab%5", "a\xA0", "'A", "\\A", "[A",
	} {
		row(input)
	}
	// Each possible byte as the final unpaired input byte, after a decoded byte.
	for b := range 256 {
		row("a0" + string([]byte{byte(b)}))
	}
}

func row(input string) {
	decoded, err := hex.DecodeString(input)
	status, badByte, message := "ok", "", "-"
	if err != nil {
		message = err.Error()
		var bad hex.InvalidByteError
		switch {
		case errors.As(err, &bad):
			status, badByte = "invalid", fmt.Sprintf("%02x", byte(bad))
		case errors.Is(err, hex.ErrLength):
			status = "odd"
		default:
			panic(err)
		}
	}
	fmt.Printf("%x\t%x\t%s\t%s\t%s\n", input, decoded, status, badByte, message)
}
