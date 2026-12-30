// Record Go 1.26.10 net/url component escaping.
package main

import (
	"errors"
	"flag"
	"fmt"
	"net/url"
	"runtime"
)

func main() {
	exhaustive := flag.Bool("all-escapes", false, "cover every two-byte suffix of a percent escape")
	flag.Parse()
	if runtime.Version() != "go1.26.10" {
		panic("URL reference results require Go 1.26.10")
	}
	fmt.Println("input_hex\tpath_escaped\tquery_escaped\tpath_unescaped_hex\tquery_unescaped_hex\tbad_escape_hex\tdiagnostic")
	if *exhaustive {
		for high := range 256 {
			for low := range 256 {
				row(string([]byte{'%', byte(high), byte(low)}))
			}
		}
		return
	}
	// Cover the complete byte classification for both escape modes.
	for value := range 256 {
		row(string([]byte{byte(value)}))
	}
	// Cover both hex digit cases and all possible decoded bytes.
	for value := range 256 {
		row(fmt.Sprintf("%%%02x", value))
	}
	for _, input := range []string{
		"", "unreserved-_.~AZ09", " !\"#$&'()*+,-./:;<=>?@[\\]^_`{|}~",
		"é ＋ 😀", "\x00a\xff", "\xf4\x8f\xbf\xbf", "\xff%20+",
		"one+two+three", "one%2Btwo+three%2b", "%2F%2f/%3F?%23#",
		"%00%ff%FF", "%252F", "abc%4", "%+1", "%-1",
		"before%4Zafter", "ok%20but%GG%XX", "q+%GG", "%%20", "%\xffx",
		"%\xc2\xa0", "%\xe2\x82", "%\t\n", "%f ", "%4a%", "%ff%2",
	} {
		row(input)
	}
}

func row(input string) {
	path, pathErr := url.PathUnescape(input)
	query, queryErr := url.QueryUnescape(input)
	bad, diagnostic := "", "-"
	if pathErr != nil || queryErr != nil {
		var pathBad, queryBad url.EscapeError
		if !errors.As(pathErr, &pathBad) || !errors.As(queryErr, &queryBad) || pathBad != queryBad {
			panic(fmt.Sprintf("unexpected errors: %v / %v", pathErr, queryErr))
		}
		if path != "" || query != "" {
			panic("unescape returned a partial value on error")
		}
		bad, diagnostic = string(pathBad), pathErr.Error()
	}
	fmt.Printf("%x\t%s\t%s\t%x\t%x\t%x\t%s\n",
		input, url.PathEscape(input), url.QueryEscape(input), path, query, bad, diagnostic)
}
