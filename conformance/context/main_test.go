package contextoracle

import (
	"context"
	"errors"
	"fmt"
	"testing"
	"testing/synctest"
	"time"
)

func TestContextFixture(t *testing.T) {
	synctest.Test(t, func(t *testing.T) {
		origin := time.Now()
		deadlineName := func(deadline time.Time, ok bool) string {
			if !ok {
				return "-"
			}
			switch deadline.Sub(origin) {
			case 0:
				return "now"
			case time.Hour:
				return "one-hour"
			case 2 * time.Hour:
				return "two-hours"
			case time.Millisecond:
				return "one-millisecond"
			default:
				t.Fatalf("unexpected deadline: %v", deadline)
				return ""
			}
		}
		describe := func(err error) string {
			if err == nil {
				return "-"
			}
			return err.Error()
		}
		row := func(name string, ctx context.Context) {
			done := "nil"
			if ch := ctx.Done(); ch != nil {
				select {
				case <-ch:
					done = "closed"
				default:
					done = "open"
				}
			}
			fmt.Printf("context-fixture\t%s\t%s\t%s\t%s\t%s\n",
				name, deadlineName(ctx.Deadline()), done,
				describe(ctx.Err()), describe(context.Cause(ctx)))
		}

		background := context.Background()
		row("background", background)
		row("todo", context.TODO())

		parent, cancelParent := context.WithCancelCause(background)
		child, cancelChild := context.WithCancelCause(parent)
		sibling, cancelSibling := context.WithCancel(parent)
		defer cancelSibling()
		row("child-pending", child)
		cancelChild(errors.New("child cause"))
		cancelParent(errors.New("parent cause"))
		cancelChild(errors.New("replacement cause"))
		row("child-first", child)
		row("parent-canceled", parent)
		row("sibling-inherits", sibling)
		late, cancelLate := context.WithCancel(parent)
		defer cancelLate()
		row("late-child", late)
		row("detached", context.WithoutCancel(parent))

		defaultCause, cancelDefault := context.WithCancelCause(background)
		cancelDefault(nil)
		row("default-cause", defaultCause)

		due, cancelDue := context.WithDeadlineCause(background, origin, errors.New("deadline cause"))
		cancelDue()
		row("immediate-deadline", due)
		zero, cancelZero := context.WithTimeout(background, 0)
		defer cancelZero()
		row("zero-timeout", zero)

		timedParent, cancelTimed := context.WithDeadlineCause(background, origin.Add(time.Hour), errors.New("parent deadline cause"))
		later, cancelLater := context.WithDeadlineCause(timedParent, origin.Add(2*time.Hour), errors.New("child deadline cause"))
		defer cancelLater()
		row("deadline-parent", timedParent)
		row("deadline-inherited", later)
		earlier, cancelEarlier := context.WithDeadline(timedParent, origin)
		defer cancelEarlier()
		row("deadline-earlier", earlier)
		cancelTimed()
		row("deadline-manual-cancel", timedParent)
		row("deadline-cancel-propagates", later)
		row("deadline-detached", context.WithoutCancel(timedParent))
		lateTimed, cancelLateTimed := context.WithDeadline(timedParent, origin)
		defer cancelLateTimed()
		row("canceled-parent-before-deadline", lateTimed)
		farther, cancelFarther := context.WithDeadline(timedParent, origin.Add(2*time.Hour))
		defer cancelFarther()
		row("canceled-parent-with-earlier-deadline", farther)

		parentTimer, cancelParentTimer := context.WithDeadlineCause(background, origin.Add(time.Millisecond), errors.New("timer cause"))
		defer cancelParentTimer()
		childTimer, cancelChildTimer := context.WithDeadline(parentTimer, origin.Add(2*time.Hour))
		defer cancelChildTimer()
		<-childTimer.Done()
		row("timer-triggered", parentTimer)
		row("timer-propagates", childTimer)
	})
}
