// Emit deterministic Go 1.26.10 timer and ticker observations.
package main

import (
	"fmt"
	"math"
	"strconv"
	"testing"
	"testing/synctest"
	"time"
)

type step struct {
	operation string
	nanos     int64
}

type scenario struct {
	name  string
	steps []step
}

var scenarios = []scenario{
	{"overdue-timer-stop", []step{
		{"timer-new", 5},
		{"timer-recv", 0},
		{"advance", 7},
		{"timer-stop", 0},
		{"timer-recv", 0},
		{"timer-stop", 0},
		{"timer-reset", 4},
		{"advance", 3},
		{"timer-recv", 0},
		{"advance", 1},
		{"timer-recv", 0},
		{"timer-recv", 0},
		{"timer-stop", 0},
	}},
	{"overdue-timer-reset", []step{
		{"timer-new", 4},
		{"advance", 8},
		{"timer-reset", 7},
		{"timer-recv", 0},
		{"advance", 30},
		{"timer-recv", 0},
		{"timer-stop", 0},
		{"timer-reset", 5},
		{"advance", 4},
		{"timer-recv", 0},
		{"advance", 1},
		{"timer-recv", 0},
	}},
	{"immediate-timer", []step{
		{"timer-new", math.MinInt64},
		{"timer-recv", 0},
		{"timer-reset", 0},
		{"timer-recv", 0},
		{"timer-reset", 5},
		{"timer-reset", -1},
		{"timer-recv", 0},
		{"timer-stop", 0},
		{"timer-new", 0},
		{"timer-stop", 0},
		{"timer-recv", 0},
	}},
	{"long-timer", []step{
		{"timer-new", math.MaxInt64},
		{"advance", 1},
		{"timer-recv", 0},
		{"timer-reset", math.MaxInt64},
		{"timer-recv", 0},
		{"timer-stop", 0},
	}},
	{"ticker-cadence", []step{
		{"ticker-new", 0},
		{"ticker-new", math.MinInt64},
		{"ticker-new", 6},
		{"ticker-recv", 0},
		{"advance", 20},
		{"ticker-recv", 0},
		{"ticker-recv", 0},
		{"advance", 3},
		{"ticker-recv", 0},
		{"advance", 1},
		{"ticker-recv", 0},
		{"advance", 12},
		{"ticker-recv", 0},
		{"ticker-recv", 0},
		{"advance", 6},
		{"ticker-recv", 0},
	}},
	{"ticker-reset-and-stop", []step{
		{"ticker-new", 6},
		{"advance", 20},
		{"ticker-reset", 5},
		{"ticker-recv", 0},
		{"ticker-reset", 0},
		{"ticker-reset", -1},
		{"advance", 4},
		{"ticker-recv", 0},
		{"advance", 1},
		{"ticker-recv", 0},
		{"advance", 17},
		{"ticker-stop", 0},
		{"ticker-recv", 0},
		{"ticker-stop", 0},
		{"ticker-reset", 3},
		{"advance", 2},
		{"ticker-recv", 0},
		{"advance", 1},
		{"ticker-recv", 0},
	}},
}

func TestTimerFixture(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		for _, scenario := range scenarios {
			run(t, scenario)
		}
	})
}

func run(t *testing.T, scenario scenario) {
	var timer *time.Timer
	var ticker *time.Ticker
	epoch := time.Now()
	fmt.Printf("timer-fixture\tscenario\t%s\t-\n", scenario.name)
	for _, step := range scenario.steps {
		d := time.Duration(step.nanos)
		result := "-"
		switch step.operation {
		case "timer-new":
			timer = time.NewTimer(d)
		case "timer-recv":
			result = tryRecv(timer.C, epoch)
		case "timer-stop":
			result = strconv.FormatBool(timer.Stop())
		case "timer-reset":
			result = strconv.FormatBool(timer.Reset(d))
		case "ticker-new":
			result = tickerResult(func() { ticker = time.NewTicker(d) })
		case "ticker-recv":
			result = tryRecv(ticker.C, epoch)
		case "ticker-stop":
			ticker.Stop()
		case "ticker-reset":
			result = tickerResult(func() { ticker.Reset(d) })
		case "advance":
			time.Sleep(d)
		default:
			t.Fatalf("unknown operation %q", step.operation)
		}
		fmt.Printf("timer-fixture\t%s\t%d\t%s\n", step.operation, step.nanos, result)
	}
}

func tryRecv(channel <-chan time.Time, epoch time.Time) string {
	select {
	case stamp := <-channel:
		return strconv.FormatInt(stamp.Sub(epoch).Nanoseconds(), 10)
	default:
		return "-"
	}
}

func tickerResult(f func()) (result string) {
	defer func() {
		if err := recover(); err != nil {
			switch err {
			case "non-positive interval for NewTicker", "non-positive interval for Ticker.Reset":
				result = "invalid"
			default:
				panic(err)
			}
		}
	}()
	f()
	return "ok"
}
