// Capture observable language behavior with the workspace's Go toolchain.
// A trace consists of nonblocking sends, receives and explicit closes.
package main

import (
	"fmt"
	"strings"
	"testing"
	"testing/synctest"
)

func step(c chan int, op byte, n int) (result string) {
	defer func() {
		if v := recover(); v != nil {
			result = fmt.Sprint(v)
		}
	}()
	switch op {
	case 's':
		select {
		case c <- n:
			return "sent"
		default:
			return "full"
		}
	case 'r':
		select {
		case v, ok := <-c:
			if !ok {
				return "closed"
			}
			return fmt.Sprint(v)
		default:
			return "empty"
		}
	case 'c':
		close(c)
		return "close"
	}
	panic("invalid trace")
}

func record(depth int, prefix string) {
	if depth > 0 {
		for _, op := range "src" {
			record(depth-1, prefix+string(op))
		}
		return
	}
	for _, capacity := range []int{-1, 0, 1, 2, 5} {
		var c chan int
		if capacity >= 0 {
			c = make(chan int, capacity)
		}
		var trace []string
		for n := range len(prefix) {
			trace = append(trace, fmt.Sprintf("%s:%d", step(c, prefix[n], n), len(c)))
		}
		fmt.Printf("channel-fixture\t%d\t%s\t%d\t%s\n", capacity, prefix, cap(c), strings.Join(trace, ","))
	}
}

func TestChannels(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		fmt.Println("channel-fixture\tcapacity\ttrace\tcap\tresults")
		record(3, "")
		for _, s := range []string{"sssrscrrrr", "sssssrsrrsrrcrrrr", "rscrcsrs"} {
			record(0, s)
		}

		// The two send/receive pairs have only one possible result regardless of
		// scheduling. The final send waits for the receive made inside select.
		data, reply := make(chan int), make(chan string)
		go func() {
			select {
			case n := <-data:
				reply <- fmt.Sprintf("%d", n*2)
			case <-chan struct{}(nil):
				panic("nil receive")
			}
			close(reply)
		}()
		select {
		case data <- 21:
		case chan byte(nil) <- 1:
			panic("nil send")
		}
		value := <-reply
		_, ok := <-reply
		fmt.Printf("channel-fixture\t0\tselect\t%d\t%s,%t\n", cap(data), value, ok)
		blocked()
	})
}

// Each Wait establishes that a worker reached its blocking operation.
func blocked() {
	buffered := make(chan int, 1)
	buffered <- 1
	for _, n := range []int{2, 3} {
		go func() { buffered <- n }()
		synctest.Wait()
	}
	first := <-buffered
	full := step(buffered, 's', 4)
	second, third := <-buffered, <-buffered
	fmt.Printf("channel-fixture\t1\trefill\t%d\t%d,%s,%d,%d\n", cap(buffered), first, full, second, third)

	buffered <- 5
	events := make(chan string, 3)
	report := func() {
		if err := recover(); err != nil {
			events <- fmt.Sprint(err)
		}
	}
	go func() {
		defer report()
		buffered <- 6
		events <- "sent"
	}()
	synctest.Wait()
	close(buffered)
	fmt.Printf("channel-fixture\t1\tclose-send\t%d\t%s,%s,%s\n",
		cap(buffered), <-events, step(buffered, 'r', 0), step(buffered, 'r', 0))

	channel := make(chan int)
	go func() {
		defer report()
		select {
		case channel <- 7:
			events <- "sent"
		case v, ok := <-channel:
			events <- fmt.Sprintf("%d,%t", v, ok)
		}
	}()
	synctest.Wait()
	waiting := len(events) == 0
	close(channel)
	fmt.Printf("channel-fixture\t0\tclose-mixed\t%d\t%t,%s\n", cap(channel), waiting, <-events)

	receivers := make(chan int)
	for range 3 {
		go func() {
			_, ok := <-receivers
			events <- fmt.Sprint(ok)
		}()
	}
	synctest.Wait()
	close(receivers)
	synctest.Wait()
	fmt.Printf("channel-fixture\t0\tclose-recv\t%d\t%s,%s,%s\n", cap(receivers), <-events, <-events, <-events)
}
