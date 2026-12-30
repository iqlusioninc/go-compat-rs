// Generate the offline JSON vectors from the Go standard library.
package main

import (
	"bytes"
	"encoding/json"
	"fmt"
)

func quote(b []byte) {
	v, err := json.Marshal(string(b))
	if err != nil {
		panic(err)
	}
	fmt.Printf("quote\t%x\t%x\n", b, v)
}

func main() {
	if probe, err := json.Marshal("\x80"); err != nil || string(probe) != `"\ufffd"` {
		panic("run with Go 1.26 and GOEXPERIMENT=nojsonv2")
	}
	for n := 0; n < 256; n++ {
		quote([]byte{byte(n)})
	}
	for _, value := range []string{
		"", "a\x00\a\t\b\f\v\r\n\x1f\x7fZ",
		"\\\"<a & b>\u2028\u2029☃", "literal \\u003c\uFFFD",
		"a\xc0\x80b\xf0\x9f", "\xed\xa0\x80", "\xf4\x90\x80\x80",
		"\xf0\x90\x80\x80\xff\x81", "\xe2\x80\xa8\xe2\x80",
		"é 🐋 \U0010FFFF", "\xe2\x82valid\x80",
	} {
		quote([]byte(value))
	}
	for _, source := range []string{
		"null", "\"<>&\"",
		"{\"&\":\"<hello>\", \"<\": 42}",
		"\"\u2028\u2029\"", "[\"A&\\\\B\",\"\\u2028\",\"é>\u2028\"]",
		"{\"a\":1,\"a\":2,\"b\":1.2300}",
	} {
		if !json.Valid([]byte(source)) {
			panic(source)
		}
		var dest bytes.Buffer
		json.HTMLEscape(&dest, []byte(source))
		fmt.Printf("escape\t%x\t%x\n", source, dest.Bytes())
	}

	for _, source := range []string{
		" 42 \n",
		" { \"a\" : \"<x>&\\\"\\\\y \", \"a\" : [ 1.00e-4 ,\n true ] } ",
		"\r\n [ \"é\u2028\u2029<\\u0026>\" ]  ",
		"\"x\xff\xe2\x80z\"",
		" {\"a\": [ \"\\\\\", \"\\\"\", \" \\t\" ]}",
	} {
		out, err := json.Marshal(json.RawMessage(source))
		if err != nil {
			panic(err)
		}
		fmt.Printf("compact\t%x\t%x\n", source, out)
	}
}
