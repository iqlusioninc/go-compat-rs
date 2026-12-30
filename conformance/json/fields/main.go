// Compare encoding/json struct dispatch with exact map membership.
package main

import (
	"encoding/json"
	"flag"
	"fmt"
	"strings"
)

type route struct {
	First   int `json:"SIGN"`
	Second  int `json:"sign"`
	Key     int `json:"key"`
	Port    int `json:"port_ID"`
	Forward int `json:"forward"`
}

func typed(name string) {
	doc, err := json.Marshal(map[string]int{name: 1})
	if err != nil {
		panic(err)
	}
	var r route
	if err := json.Unmarshal(doc, &r); err != nil {
		panic(err)
	}
	index := -1
	for i, n := range []int{r.First, r.Second, r.Key, r.Port, r.Forward} {
		if n != 0 {
			index = i
		}
	}
	fmt.Printf("field\t%x\t%d\n", name, index)
}

func main() {
	all := flag.Bool("all", false, "check every case permutation")
	flag.Parse()
	for _, name := range []string{"", "sign", "SIGN", "Sign", "ſIGN", "ſign", "SİGN", "ßign", "sıgn", "Key", "KEy", "Keyx", "port_id", "PORT_ID", "PortID", "FoRward", "forward", "ſ", "k", "KEY"} {
		typed(name)
	}
	for _, doc := range []string{
		"null", "[]", "{}", "{\"Forward\":2}",
		"{\"forward\":null}", "{\"forward\":false}",
		"{\"forward\":3,\"\\u0066orward\":4}",
		"{\"forward\":5,\"forward\":null}",
		"{\"forward\":5,\"other\":[1e400],\"other\":null}",
		"{\"forward\":1e400,\"forward\":true}",
	} {
		var obj map[string]any
		err := json.Unmarshal([]byte(doc), &obj)
		expected := "absent"
		if v, ok := obj["forward"]; ok && err == nil {
			data, e := json.Marshal(v)
			if e != nil {
				panic(e)
			}
			expected = string(data)
		}
		fmt.Printf("map\t%x\t%s\n", doc, expected)
	}
	if *all {
		for _, base := range []string{"sign", "key", "port_id", "forward"} {
			names := []string{""}
			for _, c := range base {
				variants := string(c)
				if c != '_' {
					variants += strings.ToUpper(string(c))
				}
				if c == 's' {
					variants += "ſ"
				}
				if c == 'k' {
					variants += "K"
				}
				var more []string
				for _, prefix := range names {
					for _, variant := range variants {
						more = append(more, prefix+string(variant))
					}
				}
				names = more
			}
			for _, name := range names {
				typed(name)
			}
		}
	}
}
