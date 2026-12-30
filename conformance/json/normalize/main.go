// Decode a generic value, then marshal it with encoding/json.
package main

import (
	"bufio"
	"encoding/json"
	"flag"
	"fmt"
	"math"
	"math/rand"
	"os"
	"strconv"
)

func main() {
	extra := flag.Int("extra", 0, "additional deterministic JSON number comparisons")
	flag.Parse()
	out := bufio.NewWriter(os.Stdout)
	emit := func(input string) {
		var value any
		if err := json.Unmarshal([]byte(input), &value); err != nil {
			fmt.Fprintf(out, "%x\t-\n", input)
			return
		}
		encoded, err := json.Marshal(value)
		if err != nil {
			panic(err)
		}
		fmt.Fprintf(out, "%x\t%x\n", input, encoded)
	}
	for _, input := range []string{
		"null", "true", "1.0", "[]", "{}", "{}{}", "false null", "[", "", "1e400", "1e-400", "-1e-9999",
		"[1000000000000000.25,-1344988459144.15625,5e-324]",
		"[1e-6,1e-7,1e20,1e21,1.5e300,-0,-0.0,0]",
		"[9007199254740993,18446744073709551615,-9223372036854775809,777739888888888888888.77777]",
		" [ {\"z\":\"x\\n\\b\\f\",\"<>&\":\"\\u2028\\u2029\",\"a\":2},null,true,false,1 ] ",
		"{\"a\":[{\"x\":1e400}],\"a\":2}",
		"{\"z\":1,\"a\":3,\"\\u007a\":-0}",
		"{\"x\":{\"a\":1},\"x\":{\"b\":2}}",
		"{\"é\":\"é中\",\"\\ud800\":\"\\udc00\",\"\xff\":1,\"\\ud83d\\ude00\":[]}",
		"{\"\\udbff\\udfff\":\"\\udbff\\udf80\",\"x\":\"\x80\xff\"}",
		"{\"f\":{\"a\":true,\"b\":[],\"c\":{}},\"x\":{},\"a\":[[],[],[1,2],{}]}",
		"{\"a\":1e400,\"a\":1}", "{\"a\":1,\"a\":1e400}",
	} {
		emit(input)
	}
	rng := rand.New(rand.NewSource(173))
	for i := 0; i < *extra; i++ {
		x := math.Float64frombits(rng.Uint64())
		if math.IsNaN(x) || math.IsInf(x, 0) {
			continue
		}
		a := strconv.FormatFloat(x, 'e', 20, 64)
		b := strconv.FormatUint(rng.Uint64(), 10)
		emit(fmt.Sprintf("{\"b\":[{\"z\":%s,\"a\":%s}],\"d\":2,\"\\u0064\":%d}", a, b, i))
	}
	if err := out.Flush(); err != nil {
		panic(err)
	}
}
