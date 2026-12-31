//! Compare the Go language operations recorded in conformance/channel.
use std::convert::identity;
use std::fmt::Write as _;
use std::thread;

use go_compat_channel::{Channel, Select, TryRecvError, TrySendError};

fn step(c: &Channel<usize>, op: u8, n: usize) -> String {
    match op {
        b's' => match c.try_send(n) {
            Ok(()) => "sent".into(),
            Err(TrySendError::Full(_)) => "full".into(),
            Err(e @ TrySendError::Closed(_)) => e.to_string(),
        },
        b'r' => match c.try_recv() {
            Ok(v) => v.to_string(),
            Err(TryRecvError::Empty) => "empty".into(),
            Err(TryRecvError::Closed) => "closed".into(),
        },
        b'c' => c
            .close()
            .map_or_else(|e| e.to_string(), |()| "close".into()),
        _ => unreachable!("invalid operation in fixture"),
    }
}

fn exchange() -> Result<String, Box<dyn std::error::Error>> {
    let data = Channel::<u32>::new(0);
    let reply = Channel::<String>::new(0);
    let nil = Channel::<u8>::nil();
    thread::scope(|scope| {
        scope.spawn(|| {
            let n = Select::new()
                .recv(&data, |n| n)
                .recv(&nil, |_| unreachable!("nil receive"))
                .wait();
            if let Some(n) = n {
                assert!(reply.send((n * 2).to_string()).is_ok());
            }
            assert!(reply.close().is_ok());
        });
        Select::new()
            .send(&data, 21, |sent| sent)
            .send(&nil, 1, |_| unreachable!("nil send"))
            .wait()?;
        let result = reply.recv().ok_or("no answer")?;
        Ok(format!("{result},{}", reply.recv().is_some()))
    })
}

fn parked(c: &Channel<usize>, operation: &str) -> Result<String, Box<dyn std::error::Error>> {
    let sent = |result: Result<(), go_compat_channel::SendError<usize>>| {
        result.map_or_else(|e| e.to_string(), |()| "sent".into())
    };
    Ok(match operation {
        "refill" => {
            c.try_send(1)?;
            let second = Select::new().send(c, 2, identity).start();
            let third = Select::new().send(c, 3, identity).start();
            let first = c.try_recv()?;
            let full = step(c, b's', 4);
            let trace = format!("{first},{full},{},{}", c.try_recv()?, c.try_recv()?);
            assert_eq!(second.cancel(), Some(Ok(())));
            assert_eq!(third.cancel(), Some(Ok(())));
            trace
        }
        "close-send" => {
            c.try_send(5)?;
            let blocked = Select::new().send(c, 6, sent).start();
            c.close()?;
            format!(
                "{},{},{}",
                blocked.wait(),
                step(c, b'r', 0),
                step(c, b'r', 0)
            )
        }
        "close-mixed" => {
            let pending = Select::new()
                .send(c, 7, sent)
                .recv(c, |v| format!("{},{}", v.unwrap_or_default(), v.is_some()))
                .start();
            let waiting = !pending.is_ready();
            c.close()?;
            format!("{waiting},{}", pending.wait())
        }
        "close-recv" => {
            let receivers: Vec<_> = (0..3)
                .map(|_| Select::new().recv(c, |v| v.is_some().to_string()).start())
                .collect();
            c.close()?;
            receivers
                .into_iter()
                .map(go_compat_channel::Pending::wait)
                .collect::<Vec<_>>()
                .join(",")
        }
        _ => return Err("unknown parked trace".into()),
    })
}

#[test]
fn matches_go() -> Result<(), Box<dyn std::error::Error>> {
    let mut count = 0;
    for line in include_str!("fixtures/go.tsv").lines().skip(1) {
        let mut row = line.split('\t');
        let capacity = row.next().ok_or("missing capacity")?;
        let ops = row.next().ok_or("missing trace")?;
        let c = if capacity == "-1" {
            Channel::nil()
        } else {
            Channel::new(capacity.parse()?)
        };
        let mut got = format!("{capacity}\t{ops}\t{}\t", c.capacity());
        if ops == "select" {
            got.push_str(&exchange()?);
        } else if ops.contains('-') || ops == "refill" {
            got.push_str(&parked(&c, ops)?);
        } else {
            for (n, op) in ops.bytes().enumerate() {
                if n > 0 {
                    got.push(',');
                }
                write!(got, "{}:{}", step(&c, op, n), c.len())?;
            }
        }
        assert_eq!(got, line);
        count += 1;
    }
    assert_eq!(count, 155);
    Ok(())
}
