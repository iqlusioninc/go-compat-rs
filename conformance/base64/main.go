// Record Go 1.26.10 encoding/base64 decode behavior.
package main

import (
	"encoding/base64"
	"errors"
	"fmt"
	"os"
	"runtime"
	"strings"
)

type testCase struct {
	name   string
	source []byte
}

type encodingCase struct {
	name     string
	encoding *base64.Encoding
}

func main() {
	if runtime.Version() != "go1.26.10" {
		panic(fmt.Sprintf("unexpected Go version %q", runtime.Version()))
	}
	if len(os.Args) != 1 {
		panic("this recorder takes no arguments")
	}

	encodings := []encodingCase{
		{"StdEncoding", base64.StdEncoding},
		{"URLEncoding", base64.URLEncoding},
		{"RawStdEncoding", base64.RawStdEncoding},
		{"RawURLEncoding", base64.RawURLEncoding},
	}
	cases := corpus()
	for _, enc := range encodings {
		for _, strict := range []bool{false, true} {
			active := enc.encoding
			if strict {
				active = active.Strict()
			}
			for _, test := range cases {
				decoded, err := active.DecodeString(string(test.source))
				offset := "-"
				if err != nil {
					var corrupt base64.CorruptInputError
					if !errors.As(err, &corrupt) {
						panic(fmt.Sprintf("%s/%s: unexpected error type %T: %v", enc.name, test.name, err, err))
					}
					offset = fmt.Sprint(int64(corrupt))
				}
				fmt.Printf("%s\t%s\t%t\t%x\t%x\t%s\n",
					test.name, enc.name, strict, test.source, decoded, offset)
			}
		}
	}
}

func corpus() []testCase {
	var cases []testCase
	add := func(name string, source []byte) {
		cases = append(cases, testCase{name: name, source: append([]byte(nil), source...)})
	}
	addText := func(name, source string) { add(name, []byte(source)) }

	addText("empty", "")
	for _, b := range []byte{0x00, '\n', '\r', ' ', '+', '/', '-', '_', '=', 0x80, 0xff} {
		add(fmt.Sprintf("single-%02x", b), []byte{b})
	}
	allBytes := make([]byte, 256)
	for i := range allBytes {
		allBytes[i] = byte(i)
	}
	add("all-bytes-as-source", allBytes)
	addText("decoded-all-bytes", base64.StdEncoding.EncodeToString(allBytes))

	for _, test := range []struct{ name, source string }{
		{"one-byte-padded", "Zg=="},
		{"two-byte-padded", "Zm8="},
		{"full-group", "Zm9v"},
		{"multiple-groups", "Zm9vYmFy"},
		{"std-alphabet", "+/8="},
		{"url-alphabet", "-_8="},
		{"raw-one-byte", "Zg"},
		{"raw-two-byte", "Zm8"},
		{"missing-one-padding", "Zg="},
		{"extra-padding", "Zg==="},
		{"extra-padding-after-group", "Zm9v="},
		{"leading-padding", "=Zg="},
		{"interior-padding", "Zm=8"},
		{"split-padding", "Z=g="},
		{"junk-after-padded", "Zg==x"},
		{"junk-after-group", "Zm9v!"},
		{"junk-after-multiple-groups", "Zm9v!YmFy"},
		{"second-group-invalid", "Zm9vYmFy!"},
		{"nonzero-unused-bits-two-pad", "Zh=="},
		{"nonzero-unused-bits-one-pad", "Zm9="},
		{"newline-between-groups", "Zm9v\nYmFy"},
		{"crlf-between-groups", "Zm9v\r\nYmFy"},
		{"newline-at-zero-offset", "\nZm9v"},
		{"crlf-inside-group", "Z\r\nm9v"},
		{"newline-before-junk", "Zm9v\n!"},
		{"newline-between-pad", "Zg=\n="},
		{"trailing-crlf", "Zm9v\r\n"},
		{"tab-is-not-ignored", "Zm9v\t"},
		{"nul-is-not-ignored", "Zm9v\x00"},
		{"binary-junk", "Zm9v\xff"},
		{"bad-second-pad", "Zm9vZg=\n!"},
		{"missing-second-pad", "Zm9vZg=\n"},
		{"strict-before-junk", "Zm9vZh=\r\n=\n!"},
		{"strict-raw-offset", "Zh\r\n"},
		{"strict-pad-offset", "Zm9=\r\n"},
		{"partial-raw-tail", "Zm9vZh"},
		{"partial-raw-noisy-tail", "Zm9vZm9\r\n"},
		{"decoded-all-url", base64.RawURLEncoding.EncodeToString(allBytes)},
	} {
		addText(test.name, test.source)
	}

	for _, groups := range []int{1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17} {
		full := strings.Repeat("QUJD", groups)
		name := fmt.Sprintf("fast-groups-%02d", groups)
		addText(name, full)
		addText(name+"-junk", full+"!")
	}

	return cases
}
