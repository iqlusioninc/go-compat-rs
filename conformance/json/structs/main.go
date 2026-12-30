// Run with GOEXPERIMENT=nojsonv2. Only encoding/json and the standard
// library are involved. Preserve raw messages as bytes for the Rust host.
package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"os"
)

type Item struct {
	Label string `json:"label"`
	Count uint32 `json:"count"`
}

type Message struct {
	Account  *Item           `json:"account"`
	Enabled  bool            `json:"enabled"`
	Limit    uint64          `json:"limit"`
	Sequence uint64          `json:"sequence,string"`
	Items    []Item          `json:"items"`
	Data     []byte          `json:"data"`
	Custom   json.RawMessage `json:"custom"`
}

func main() {
	if len(os.Args) > 1 && os.Args[1] == "--methods" {
		methods()
		return
	}
	for _, text := range []string{
		`{}`,
		`null`,
		`{"unknown":{"member":[true,1,"two"]}}`,
		`{"account":null,"custom":null}`,
		`{"account":{"label":"one","count":1},"ACCOUNT":{"label":null,"count":2}}`,
		`{"account":{"label":"one","count":1},"account":null,"account":{"count":3}}`,
		`{"enabled":true,"ENABLED":null,"limit":18446744073709551615,"sequence":"123"}`,
		`{"sequence":"7","sequence":null}`,
		`{"items":[{"label":"a","count":2},{"label":"b"}],"items":[{"count":1}],"items":[{},{}]}`,
		`{"items":[{"label":"a"}],"items":[],"items":[{}]}`,
		`{"items":[{"label":"a"}],"items":null,"items":[{}]}`,
		`{"items":[null,{},{"count":3}]}`,
		`{"data":"A\rR=\n="}`,
		`{"data":[1,2,3],"data":[null,9]}`,
		`{"data":[0,255],"data":null}`,
		`{"data":[]}`,
		`{"custom":  { "x" : 3, "x": 2, "html":"<>" } }`,
		`{"custom":"old","CUSTOM":[ 0.1, 10.0 ]}`,
		`{"account":{"label":5}}`,
		`{"items":[{"count":4294967296}]}`,
		`{"account":false}`,
		`{"account":{"count":null},"items":"bad"}`,
		`{"enabled":2,"limit":"1"}`,
		`{"account":{"count":"1"},"enabled":1}`,
		`{"enabled":2,"sequence":"\""}`,
		`{"enabled":2,"sequence":"\"value\""}`,
		`{"enabled":2,"sequence":"\"value\" "}`,
		`{"enabled":2,"sequence":"\"\\a\""}`,
		`{"enabled":2,"sequence":"\"\\'\""}`,
		`{"enabled":2,"sequence":"\"unterminated"}`,
		`{"enabled":2,"sequence":"\"\\uD800\""}`,
		`{"enabled":2,"sequence":"nl"}`,
		`{"enabled":2,"sequence":"false"}`,
		`{"enabled":2,"sequence":"@"}`,
		`{"enabled":2,"sequence":"\"\u0007\""}`,
		`{"sequence":"no"}`,
		`{"sequence":"-1"}`,
		`{"sequence":1}`,
		`{"limit":18446744073709551616}`,
		`{"data":"A\rQ=\nZ"}`,
		`{"data":[256]}`,
		`{"data":[0,"wrong"]}`,
		`{"data":[1.5]}`,
		`{"limit":1e3}`,
		`{"ACCOUNT":{"COUNT":"1"}}`,
		`[]`,
		`{"items":[{"label":true}],"custom":false}`,
	} {
		var msg Message
		if err := json.Unmarshal([]byte(text), &msg); err != nil {
			fmt.Printf("%s\terr\t%s\n", text, err)
			continue
		}
		// Go list lengths and decoded numbers are the host-facing values.
		if msg.Items == nil {
			msg.Items = []Item{}
		}
		normalized, err := json.Marshal(map[string]any{
			"account": msg.Account, "enabled": msg.Enabled, "limit": msg.Limit, "sequence": msg.Sequence,
			"items": msg.Items, "data": msg.Data, "custom": []byte(msg.Custom),
		})
		if err != nil {
			panic(err)
		}
		fmt.Printf("%s\tok\t%s\n", text, normalized)
	}
}

type Code struct {
	projected *string
}

func (code *Code) UnmarshalJSON(input []byte) error {
	var value string
	if err := json.Unmarshal(input, &value); err != nil {
		return err
	}
	if value == "reject" {
		return errors.New("rejected code")
	}
	projected := "code:" + value
	code.projected = &projected
	return nil
}

type Rows []Item

func (rows *Rows) UnmarshalJSON(input []byte) error {
	var fresh []Item
	if err := json.Unmarshal(input, &fresh); err != nil {
		return err
	}
	*rows = fresh
	return nil
}

type Request struct {
	Enabled bool `json:"enabled"`
	Code    Code `json:"code"`
	Rows    Rows `json:"rows"`
}

func methods() {
	for _, text := range []string{
		`{}`,
		`{"code":null}`,
		`{"code":""}`,
		`{"code":"ab"}`,
		`{"code":"\u00e9\ud800"}`,
		`{"code":"ab","CODE":"cd"}`,
		`{"code":"ab","code":null}`,
		`{"code":123,"code":"valid"}`,
		`{"code":{"value":"abc"}}`,
		`{"enabled":1,"code":"ab"}`,
		`{"enabled":1,"code":"reject"}`,
		`{"code":"reject","enabled":1}`,
		`{"rows":[{"label":"a"}],"rows":[{"count":1}]}`,
		`{"rows":[{"label":"a"}],"rows":null}`,
		`{"rows":[{"count":-1}],"code":"reject"}`,
		`{"rows":[{"label":false}]}`,
	} {
		var msg Request
		if err := json.Unmarshal([]byte(text), &msg); err != nil {
			fmt.Printf("%s\terr\t%s\n", text, err)
			continue
		}
		if msg.Rows == nil {
			msg.Rows = Rows{}
		}
		normalized, err := json.Marshal(map[string]any{
			"enabled": msg.Enabled, "code": msg.Code.projected, "rows": msg.Rows,
		})
		if err != nil {
			panic(err)
		}
		fmt.Printf("%s\tok\t%s\n", text, normalized)
	}
}
