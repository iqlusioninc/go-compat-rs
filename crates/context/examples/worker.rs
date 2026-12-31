//! A scheduled producer and a worker that can stop during a receive.

use std::convert::identity;
use std::error::Error;
use std::thread;

use go_compat_channel::{Channel, Select};
use go_compat_context::{Context, SelectContextExt};
use go_compat_sync::WaitGroup;
use go_compat_timer::Ticker;

fn main() -> Result<(), Box<dyn Error>> {
    let (ctx, shutdown) = Context::background().with_cancel();
    let group = WaitGroup::new();
    let task = group.task()?;
    let ticker = Ticker::new(1_000_000)?;
    let jobs = Channel::new(0);
    let input = jobs.clone();

    let worker = thread::spawn(move || {
        let _task = task;
        let mut processed = 0;
        while let Some(timestamp) = Select::new()
            .recv(&input, identity)
            .done(&ctx, |_| None)
            .wait()
        {
            println!("scheduled at {timestamp:?}");
            processed += 1;
        }
        processed
    });

    for _ in 0..3 {
        jobs.send(ticker.recv())?;
    }
    ticker.stop();
    shutdown.cancel();
    group.wait();
    assert_eq!(worker.join().map_err(|_| "worker panicked")?, 3);
    Ok(())
}
