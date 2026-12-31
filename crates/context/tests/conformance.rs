//! Cancellation observations shared with the pinned Go context oracle.

use std::fmt::Write as _;
use std::io;
use std::sync::Arc;
use std::time::{Duration, Instant};

use go_compat_context::{Cause, Context, Error};

const HOUR: Duration = Duration::from_secs(3_600);
const MILLISECOND: Duration = Duration::from_millis(1);

fn cause(message: &'static str) -> Cause {
    Arc::new(io::Error::other(message))
}

fn row(output: &mut String, name: &str, ctx: &Context, origin: Instant) -> std::fmt::Result {
    let deadline = match ctx.deadline() {
        None => "-",
        Some(deadline) if deadline == origin => "now",
        Some(deadline) if deadline == origin + HOUR => "one-hour",
        Some(deadline) if deadline == origin + 2 * HOUR => "two-hours",
        Some(deadline) if deadline == origin + MILLISECOND => "one-millisecond",
        Some(_) => "unexpected",
    };
    let done = match ctx.done() {
        None => "nil",
        Some(done) if done.is_ready() => "closed",
        Some(_) => "open",
    };
    let error = ctx.err().map_or_else(|| "-".into(), |err| err.to_string());
    let cause = ctx
        .cause()
        .map_or_else(|| "-".into(), |err| err.to_string());
    writeln!(output, "{name}\t{deadline}\t{done}\t{error}\t{cause}")
}

#[test]
fn matches_go() -> Result<(), Box<dyn std::error::Error>> {
    let mut output = String::new();
    let origin = Instant::now();
    let background = Context::background();
    row(&mut output, "background", &background, origin)?;
    row(&mut output, "todo", &Context::todo(), origin)?;

    let (parent, cancel_parent) = background.with_cancel_cause();
    let (child, cancel_child) = parent.with_cancel_cause();
    let (sibling, _) = parent.with_cancel();
    row(&mut output, "child-pending", &child, origin)?;
    cancel_child.cancel(Some(cause("child cause")));
    cancel_parent.cancel(Some(cause("parent cause")));
    cancel_child.cancel(Some(cause("replacement cause")));
    row(&mut output, "child-first", &child, origin)?;
    row(&mut output, "parent-canceled", &parent, origin)?;
    row(&mut output, "sibling-inherits", &sibling, origin)?;
    let (late, _) = parent.with_cancel();
    row(&mut output, "late-child", &late, origin)?;
    row(&mut output, "detached", &parent.without_cancel(), origin)?;

    let (default_cause, cancel_default) = background.with_cancel_cause();
    cancel_default.cancel(None);
    row(&mut output, "default-cause", &default_cause, origin)?;

    let (due, cancel_due) =
        background.with_deadline_cause(origin, Some(cause("deadline cause")))?;
    cancel_due.cancel();
    row(&mut output, "immediate-deadline", &due, origin)?;
    let before_zero = Instant::now();
    let (zero, _) = background.with_timeout(Duration::ZERO)?;
    let zero_deadline = zero
        .deadline()
        .ok_or_else(|| io::Error::other("zero timeout has no deadline"))?;
    assert!(before_zero <= zero_deadline);
    assert!(zero_deadline <= Instant::now());
    row(&mut output, "zero-timeout", &zero, zero_deadline)?;

    let (timed_parent, cancel_timed) =
        background.with_deadline_cause(origin + HOUR, Some(cause("parent deadline cause")))?;
    let (later, _) =
        timed_parent.with_deadline_cause(origin + 2 * HOUR, Some(cause("child deadline cause")))?;
    row(&mut output, "deadline-parent", &timed_parent, origin)?;
    row(&mut output, "deadline-inherited", &later, origin)?;
    let (earlier, _) = timed_parent.with_deadline(origin)?;
    row(&mut output, "deadline-earlier", &earlier, origin)?;
    cancel_timed.cancel();
    row(&mut output, "deadline-manual-cancel", &timed_parent, origin)?;
    row(&mut output, "deadline-cancel-propagates", &later, origin)?;
    row(
        &mut output,
        "deadline-detached",
        &timed_parent.without_cancel(),
        origin,
    )?;
    let (late_timed, _) = timed_parent.with_deadline(origin)?;
    row(
        &mut output,
        "canceled-parent-before-deadline",
        &late_timed,
        origin,
    )?;
    let (farther, _) = timed_parent.with_deadline(origin + 2 * HOUR)?;
    row(
        &mut output,
        "canceled-parent-with-earlier-deadline",
        &farther,
        origin,
    )?;

    let (parent_timer, _) =
        background.with_deadline_cause(origin + MILLISECOND, Some(cause("timer cause")))?;
    let (child_timer, _) = parent_timer.with_deadline(origin + 2 * HOUR)?;
    assert_eq!(child_timer.wait(), Error::DeadlineExceeded);
    row(&mut output, "timer-triggered", &parent_timer, origin)?;
    row(&mut output, "timer-propagates", &child_timer, origin)?;

    assert_eq!(output, include_str!("fixtures/go.tsv"));
    Ok(())
}
