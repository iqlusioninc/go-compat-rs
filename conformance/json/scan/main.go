// Record Go's single-document and streaming JSON scanners separately.
package main

import (
	"bufio"
	"bytes"
	"encoding/hex"
	"encoding/json"
	"flag"
	"fmt"
	"math/rand"
	"os"
)

func scan(input []byte, stream bool) string {
	var raw json.RawMessage
	var err error
	if stream {
		err = json.NewDecoder(bytes.NewReader(input)).Decode(&raw)
	} else {
		err = json.Unmarshal(input, &raw)
	}
	if err != nil {
		return "err:" + err.Error()
	}
	return "ok:" + hex.EncodeToString(raw)
}

func main() {
	extra := flag.Int("extra", 0, "additional deterministic scanner comparisons")
	flag.Parse()
	out := bufio.NewWriter(os.Stdout)
	emit := func(input []byte) {
		text := "-"
		if trimmed := bytes.TrimSpace(input); len(trimmed) > 0 && trimmed[0] == '"' {
			var str string
			if err := json.Unmarshal(input, &str); err == nil {
				text = "+" + hex.EncodeToString([]byte(str))
			}
		}
		fmt.Fprintf(out, "%x\t%s\t%s\t%s\n", input, scan(input, false), scan(input, true), text)
	}
	for _, src := range []string{
		"", "\t\n ", " true\r\n false", " [] []", "0 1", "null!", "01", "1-2", "  7.25e2-3.5", " -0.0-0", "truefalse",
		"  -0 \t", " tr", "nux", "1e", "1e+", "-0.", "1e3000", "[", "[ ] ", "[1,", "[1,]",
		"[true,false,-0.1e+2,null]", "  {\"a\":1,\"a\":2}\n", "{", "{\"\":", "{\"\":}", "{a}",
		"\"\"", "\"\\u0041\\/\\r\\n\\t\\b\\f\\\"\\\\\"", "\"\\uD83D\\uDE00\"", "\"\\ud83d\\u0041\"",
		"\"\\ude00\\ud83d\"", "\"x\x80\xff\xc0\xaf\"", "\"\\uq\"", "\"\\u123", "\"\\a\"", "\"x\n\"",
		" [ {\"z\":\t [true] }, {} ] ", " { \"a\" : \"x\\\"y\" } trailing", "\"é中😀\"",
	} {
		emit([]byte(src))
	}
	if *extra > 0 {
		for i := 0; i < 256; i++ {
			for _, prefix := range []string{"", "-", "1.", "1e", "fal", "{\"a\"", "[true", "\"\\", "\"\\u002", "\"x", "null"} {
				emit(append([]byte(prefix), byte(i), '"', '}'))
			}
		}
		rng := rand.New(rand.NewSource(172))
		seed := []byte(" \r\n[{\"a\":[null,true,false,-1.23e+2],\"b\":\"\\ud834\\udd1e\\n\"}]  ")
		for i := 0; i < *extra; i++ {
			sample := bytes.Clone(seed)
			for edits := 1 + rng.Intn(5); edits > 0; edits-- {
				sample[rng.Intn(len(sample))] = byte(rng.Intn(256))
			}
			emit(sample[:rng.Intn(len(sample)+1)])
		}
	}
	if err := out.Flush(); err != nil {
		panic(err)
	}
}
