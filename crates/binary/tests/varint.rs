//! Compare Rust varint behavior to the Go standard library.

use go_compat_binary::{
    BufferTooSmall, DecodeError, MAX_VARINT_LEN64, encoded_uvarint_len, encoded_varint_len,
    put_uvarint, put_varint, uvarint, varint,
};

type TestError = Box<dyn std::error::Error>;

fn bytes(raw: &str) -> Result<Vec<u8>, TestError> {
    let (pairs, rest) = raw.as_bytes().as_chunks::<2>();
    assert!(rest.is_empty(), "odd hex string: {raw}");
    pairs
        .iter()
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

fn go_result<T>(value: T, count: isize) -> Result<(T, usize), DecodeError> {
    match count.cmp(&0) {
        std::cmp::Ordering::Less => Err(DecodeError::Overflow {
            bytes_read: count.unsigned_abs(),
        }),
        std::cmp::Ordering::Equal => Err(DecodeError::Incomplete),
        std::cmp::Ordering::Greater => Ok((value, count.unsigned_abs())),
    }
}

#[test]
fn matches_go_slice_varints() -> Result<(), TestError> {
    let fixtures = include_str!("fixtures/varint.tsv");
    assert_eq!(fixtures.lines().count(), 55);
    for line in fixtures.lines() {
        let columns: Vec<_> = line.split('\t').collect();
        let mut dst = [0xa5; MAX_VARINT_LEN64 + 1];
        match columns.as_slice() {
            ["read", raw, u, nu, i, ni] => {
                let input = bytes(raw)?;
                assert_eq!(
                    uvarint(&input),
                    go_result(u.parse()?, nu.parse()?),
                    "{line}"
                );
                assert_eq!(varint(&input), go_result(i.parse()?, ni.parse()?), "{line}");
            }
            ["putu", value, raw] => {
                let input = value.parse()?;
                let expected = bytes(raw)?;
                assert_eq!(encoded_uvarint_len(input), expected.len(), "{line}");
                let bytes = go_compat_binary::uvarint_bytes(input);
                assert_eq!(bytes.len(), expected.len());
                assert!(bytes.eq(expected.iter().copied()), "{line}");
                assert_eq!(put_uvarint(&mut dst, input), Ok(expected.len()), "{line}");
                assert_eq!(&dst[..expected.len()], expected, "{line}");
                assert_eq!(dst[expected.len()], 0xa5, "{line}");
            }
            ["puti", value, raw] => {
                let input = value.parse()?;
                let expected = bytes(raw)?;
                assert_eq!(encoded_varint_len(input), expected.len(), "{line}");
                let bytes = go_compat_binary::varint_bytes(input);
                assert_eq!(bytes.len(), expected.len());
                assert!(bytes.eq(expected.iter().copied()), "{line}");
                assert_eq!(put_varint(&mut dst, input), Ok(expected.len()), "{line}");
                assert_eq!(&dst[..expected.len()], expected, "{line}");
                assert_eq!(dst[expected.len()], 0xa5, "{line}");
            }
            _ => return Err(format!("invalid fixture row: {line}").into()),
        }
    }
    Ok(())
}

#[test]
fn short_buffers_are_left_unwritten() {
    let mut dst = [0xa5; 1];
    let expected = Err(BufferTooSmall {
        required: 2,
        available: 1,
    });
    assert_eq!(put_uvarint(&mut dst, 128), expected);
    assert_eq!(dst, [0xa5]);
    assert_eq!(put_varint(&mut dst, -65), expected);
    assert_eq!(dst, [0xa5]);
    assert_eq!(
        put_uvarint(&mut [], 0),
        Err(BufferTooSmall {
            required: 1,
            available: 0,
        })
    );
}
