//! Borrowed host/port and typed diagnostic comparisons with Go.

use go_compat_net::{AddrError, AddrErrorKind, split_host_port, split_host_port_bytes};

type TestError = Box<dyn std::error::Error>;

fn bytes(raw: &str) -> Result<Vec<u8>, TestError> {
    let (pairs, tail) = raw.as_bytes().as_chunks::<2>();
    assert!(tail.is_empty(), "odd fixture hex: {raw}");
    pairs
        .iter()
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

#[test]
fn matches_go_split_host_port() -> Result<(), TestError> {
    let extra = std::env::var_os("GO_COMPAT_NET_CASES")
        .map(std::fs::read_to_string)
        .transpose()?;
    let fixture = extra
        .as_deref()
        .unwrap_or(include_str!("fixtures/host-port.tsv"));
    assert!(fixture.lines().count() > 1);
    for row in fixture.lines().skip(1) {
        let parts: Vec<_> = row.split('\t').collect();
        let [input, status, host, port, why, diagnostic] = parts.as_slice() else {
            return Err(format!("invalid fixture row: {row}").into());
        };
        let address = bytes(input)?;
        let actual = split_host_port_bytes(&address);
        let utf8 = std::str::from_utf8(&address).ok();
        if let Some(text) = utf8 {
            assert_eq!(
                split_host_port(text).map(|(h, p)| (h.as_bytes(), p.as_bytes())),
                actual,
                "{row}"
            );
        }
        match *status {
            "ok" => {
                let host = bytes(host)?;
                let port = bytes(port)?;
                assert_eq!(actual, Ok((host.as_slice(), port.as_slice())), "{row}");
            }
            "err" => {
                let kind = match *why {
                    "missing port in address" => AddrErrorKind::MissingPort,
                    "missing ']' in address" => AddrErrorKind::MissingBracket,
                    "too many colons in address" => AddrErrorKind::TooManyColons,
                    "unexpected '[' in address" => AddrErrorKind::UnexpectedOpenBracket,
                    "unexpected ']' in address" => AddrErrorKind::UnexpectedCloseBracket,
                    _ => return Err(format!("unknown Go error kind: {why}").into()),
                };
                assert_eq!(
                    actual,
                    Err(AddrError {
                        address: &address,
                        kind
                    }),
                    "{row}"
                );
                if let Err(error) = actual {
                    let expected_message = bytes(diagnostic)?;
                    assert_eq!(error.message_bytes().collect::<Vec<_>>(), expected_message);
                    if utf8.is_some() {
                        assert_eq!(error.to_string().as_bytes(), expected_message);
                    }
                }
            }
            _ => return Err(format!("unknown fixture status: {status}").into()),
        }
    }
    Ok(())
}
