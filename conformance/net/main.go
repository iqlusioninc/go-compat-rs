// Record Go 1.26.10 net.SplitHostPort.
package main

import (
	"errors"
	"flag"
	"fmt"
	"net"
)

func main() {
	all := flag.Bool("all", false, "exercise every short arrangement of address delimiters")
	flag.Parse()
	fmt.Println("input_hex\tstatus\thost_hex\tport_hex\twhy\tdiagnostic_hex")
	if *all {
		enumerate(nil, 7)
		return
	}
	for _, input := range []string{
		// Host and port validation belongs to callers.
		"", "host", "1.2.3.4", "example.org:443", "1.2.3.4:80",
		"a.example:+1", "h:65535", "h:65536", "h:0", "h:x",
		":", ":80", "h:", "host:http", " host : port ",
		// Bracketed names and IPv6, with and without a zone.
		"[::1]:443", "[::1]", "[:]:", "[]:", "[]:80",
		"[h]:x", "[fe80::1%eth0]:80", "hostname%zone:service",
		"::1:5", "a:b:1", "http://h:1",
		// Exercise the exact branch order for malformed delimiters.
		"[", "[h", "[h:", "[::1", "[::1]:443:1",
		"[h]:x:y", "[h]garbage:80", "[a]b:1", "[h]80",
		"[h]]:", "[h]:]", "[h]:[", "[[h]:80", "h[:80",
		"h]:80", "a]:1", "]h:[", "h:[1]", "[[[x]:y",
		// Go strings need not be UTF-8 or DNS-safe.
		"é:８０", "[é:界]:π", "\x00:80", "\xff:80",
		"host:\xff", "\xe2\x82", "[\xff:80",
		"[\xff]:p", "\xff]:80", "a\n:b", "a\r",
	} {
		row(input)
	}
}

// Include raw bytes to check that UTF-8 validity never changes splitting.
func enumerate(prefix []byte, remaining int) {
	row(string(prefix))
	if remaining > 0 {
		for _, c := range []byte{':', '[', ']', 'a', '0', 0xff} {
			enumerate(append(prefix, c), remaining-1)
		}
	}
}

func row(input string) {
	host, port, err := net.SplitHostPort(input)
	if err == nil {
		fmt.Printf("%x\tok\t%x\t%x\t-\t-\n", input, host, port)
		return
	}
	var addr *net.AddrError
	if !errors.As(err, &addr) || addr.Addr != input {
		panic(err)
	}
	fmt.Printf("%x\terr\t\t\t%s\t%x\n", input, addr.Err, err.Error())
}
