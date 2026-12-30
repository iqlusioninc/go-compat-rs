// Record binary.ReadUvarint and binary.ReadVarint using Go 1.26.10.
package main

import (
	"encoding/binary"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"strings"
)

var stopped = errors.New("reader stopped")

type reader struct {
	input []byte
	read  int
	calls int
	fail  bool
}

func (r *reader) ReadByte() (byte, error) {
	r.calls++
	if r.read == len(r.input) {
		if r.fail {
			return 0xff, stopped
		}
		return 0xff, io.EOF
	}
	b := r.input[r.read]
	r.read++
	return b, nil
}

func main() {
	fmt.Println("input_hex\tend\tunsigned\tsigned\terror\tbytes_read\tcalls")
	cases := []struct {
		input string
		fail  bool
	}{
		{"", false},
		{"", true},
		{"00", false},
		{"01", false},
		{"7f80", false},
		{"8001", false},
		{"ff7f", false},
		{"ac0201", true},
		{"8000", false},
		{"8100", false},
		{"81", false},
		{"81", true},
		{"ff8182", false},
		{"ff8182", true},
		{strings.Repeat("80", 9), false},
		{strings.Repeat("ff", 9), false},
		{strings.Repeat("ff", 9), true},
		{strings.Repeat("80", 9) + "00", false},
		{strings.Repeat("80", 9) + "01", false},
		{strings.Repeat("ff", 9) + "01", false},
		{strings.Repeat("ff", 9) + "02", false},
		{strings.Repeat("ff", 9) + "7f00", false},
		{strings.Repeat("80", 10), false},
		{strings.Repeat("80", 10) + "00", false},
		{strings.Repeat("ff", 10) + "00", false},
		{strings.Repeat("fe", 10) + "00", false},
	}
	for _, c := range cases {
		data, err := hex.DecodeString(c.input)
		if err != nil {
			panic(err)
		}
		r := reader{input: data, fail: c.fail}
		s := r
		unsigned, err := binary.ReadUvarint(&r)
		signed, signedErr := binary.ReadVarint(&s)
		if r.read != s.read || r.calls != s.calls || fmt.Sprint(err) != fmt.Sprint(signedErr) {
			panic("signed read differed from unsigned byte consumption")
		}
		end := "eof"
		if c.fail {
			end = "reader_error"
		}
		fmt.Printf("%s\t%s\t%d\t%d\t%s\t%d\t%d\n", c.input, end, unsigned, signed, errName(err), r.read, r.calls)
	}
}

func errName(err error) string {
	switch err {
	case nil:
		return "ok"
	case io.EOF:
		return "EOF"
	case io.ErrUnexpectedEOF:
		return "unexpected EOF"
	case stopped:
		return stopped.Error()
	default:
		return err.Error()
	}
}
