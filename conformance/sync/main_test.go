// Record repeatable observations of sync.WaitGroup, Once and Cond.
package sync_test

import (
	"fmt"
	"sync"
	"sync/atomic"
	"testing"
	"testing/synctest"
)

func TestSync(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		var group sync.WaitGroup
		var completed atomic.Int32
		for generation := range 2 {
			for range 2 {
				group.Go(func() { completed.Add(1) })
			}
			group.Wait()
			fmt.Printf("sync-fixture\twaitgroup\tgeneration-%d\t%d\n", generation, completed.Load())
		}

		var once sync.Once
		calls := 0
		func() {
			defer func() { _ = recover() }()
			once.Do(func() {
				calls++
				panic("initializer")
			})
		}()
		once.Do(func() { calls++ })
		fmt.Printf("sync-fixture\tonce\tpanic-publication\t%d\n", calls)

		cond := sync.NewCond(&sync.Mutex{})
		var woken atomic.Int32
		cond.Signal()
		for range 3 {
			go func() {
				cond.L.Lock()
				cond.Wait()
				woken.Add(1)
				cond.L.Unlock()
			}()
		}
		// Wait for every runnable goroutine to block before counting.
		synctest.Wait()
		fmt.Printf("sync-fixture\tcond\tearly-signal\t%d\n", woken.Load())
		cond.Signal()
		synctest.Wait()
		fmt.Printf("sync-fixture\tcond\tsignal\t%d\n", woken.Load())
		cond.Broadcast()
		synctest.Wait()
		fmt.Printf("sync-fixture\tcond\tbroadcast\t%d\n", woken.Load())
	})
}
