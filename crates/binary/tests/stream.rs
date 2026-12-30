//! Compare streamed varints and byte consumption against Go.

use core::{convert::Infallible, ops::ControlFlow};
use go_compat_binary::{ReadFailure, ReadResult, UvarintDecoder, read_uvarint, read_varint};

type TestError = Box<dyn std::error::Error>;

fn bytes(raw: &str) -> Result<Vec<u8>, TestError> {
    let (pairs, rest) = raw.as_bytes().as_chunks::<2>();
    assert!(rest.is_empty(), "odd hex string: {raw}");
    pairs
        .iter()
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

struct Reader<'a> {
    rest: &'a [u8],
    calls: usize,
    fail: bool,
}

impl Reader<'_> {
    fn next(&mut self) -> Result<Option<u8>, &'static str> {
        self.calls += 1;
        if let Some((&byte, rest)) = self.rest.split_first() {
            self.rest = rest;
            return Ok(Some(byte));
        }
        if self.fail {
            return Err("reader stopped");
        }
        Ok(None)
    }
}

fn incremental(mut input: &[u8]) -> ReadResult<u64> {
    let mut decoder = UvarintDecoder::new();
    while let Some((&byte, rest)) = input.split_first() {
        input = rest;
        match decoder.push(byte) {
            ControlFlow::Continue(next) => decoder = next,
            ControlFlow::Break(result) => return result,
        }
    }
    Err(decoder.finish())
}

fn outcome<T: Copy, E: core::fmt::Display>(result: &ReadResult<T, E>) -> (T, usize, String) {
    match result {
        Ok((value, used)) => (*value, *used, "ok".to_owned()),
        Err(ReadFailure {
            partial,
            bytes_read,
            error,
        }) => (*partial, *bytes_read, error.to_string()),
    }
}

#[test]
fn matches_go_byte_reader() -> Result<(), TestError> {
    for line in include_str!("fixtures/read-varint.tsv").lines().skip(1) {
        let columns: Vec<_> = line.split('\t').collect();
        let [raw, end, unsigned, signed, error, bytes_read, calls] = columns.as_slice() else {
            return Err(format!("invalid fixture row: {line}").into());
        };
        let input = bytes(raw)?;
        let expected_bytes = bytes_read.parse()?;
        let expected_calls = calls.parse()?;
        let expected_unsigned = (unsigned.parse()?, expected_bytes, (*error).to_owned());
        let expected_signed = (signed.parse()?, expected_bytes, (*error).to_owned());

        let mut reader = Reader {
            rest: &input,
            calls: 0,
            fail: *end == "reader_error",
        };
        let result = read_uvarint(|| reader.next());
        assert_eq!(outcome(&result), expected_unsigned, "{line}");
        assert_eq!(reader.calls, expected_calls, "{line}");
        assert_eq!(reader.rest, &input[expected_bytes..], "{line}");

        reader.rest = &input;
        reader.calls = 0;
        let result = read_varint(|| reader.next());
        assert_eq!(outcome(&result), expected_signed, "{line}");
        assert_eq!(reader.calls, expected_calls, "{line}");
        assert_eq!(reader.rest, &input[expected_bytes..], "{line}");

        if !reader.fail {
            let result: ReadResult<u64, Infallible> = incremental(&input);
            assert_eq!(outcome(&result), expected_unsigned, "{line}");
        }
    }
    Ok(())
}
