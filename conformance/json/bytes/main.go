// Compare encoding/json decoding into a plain byte slice.
package main

import (
	"bufio"
	"encoding/json"
	"flag"
	"fmt"
	"os"
)

func main() {
	exhaustive := flag.Bool("exhaustive", false, "also compare short strings of mixed base64, padding and separators")
	flag.Parse()
	out := bufio.NewWriter(os.Stdout)
	emit := func(raw string) {
		var data []byte
		err := json.Unmarshal([]byte(raw), &data)
		switch {
		case err != nil:
			fmt.Fprintf(out, "%x\terr\t%x\n", raw, err.Error())
		case data == nil:
			fmt.Fprintf(out, "%x\tnil\t-\n", raw)
		default:
			fmt.Fprintf(out, "%x\tok\t0x%x\n", raw, data)
		}
	}
	for _, raw := range []string{
		"null", "{}", "false", "1", "[]", "[null,1,255]", "[true]", "[[1]]",
		"[1.0]", "[-0]", "[256]", "[1e0]", "[\"123\"]", "[{},4]",
	} {
		emit(raw)
	}
	stringCase := func(s string) {
		data, err := json.Marshal(s)
		if err != nil {
			panic(err)
		}
		emit(string(data))
	}
	for _, s := range []string{
		"", "\r\n", "YQ==", "YR==", "YWJ=", "YWJj", "YWJjZA==", "YWJjZGU=",
		"A\nB=\r\n=", "AB=\nB", "\nA", "A\rB\n", "A===", "AB=", "==", "BA==\r\nB",
		"YmFzZTY0IQ==", "π", "__8=", "//8=", "////", "+++/", "Q Q==", "/x==", "////O/8=",
	} {
		stringCase(s)
	}
	if *exhaustive {
		const alphabet = "A/=_\nB"
		var visit func(string)
		visit = func(prefix string) {
			stringCase(prefix)
			if len(prefix) == 7 {
				return
			}
			for _, c := range alphabet {
				visit(prefix + string(c))
			}
		}
		visit("")
	}
	if err := out.Flush(); err != nil {
		panic(err)
	}
}
