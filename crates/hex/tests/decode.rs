//! Hex decoding, partial results and diagnostics from Go.

use go_compat_hex::{DecodeError, DecodeFailure, decode, validate};

type TestError = Box<dyn std::error::Error>;

fn fixture_bytes(raw: &str) -> Result<Vec<u8>, TestError> {
    let (pairs, rest) = raw.as_bytes().as_chunks::<2>();
    assert!(rest.is_empty(), "odd fixture hex: {raw}");
    pairs
        .iter()
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

#[test]
fn matches_go_decode_string() -> Result<(), TestError> {
    let fixture = include_str!("fixtures/decode.tsv");
    assert_eq!(fixture.lines().count(), 281);
    for row in fixture.lines().skip(1) {
        let columns: Vec<_> = row.split('\t').collect();
        let [input, output, status, bad_byte, error] = columns.as_slice() else {
            return Err(format!("invalid fixture row: {row}").into());
        };
        let input = fixture_bytes(input)?;
        let output = fixture_bytes(output)?;
        let expected = match *status {
            "ok" => {
                assert_eq!(*error, "-");
                assert_eq!(validate(&input), Ok(output.len()), "{row:?}");
                assert_eq!(decode(&input), Ok(output), "{row:?}");
                continue;
            }
            "invalid" => DecodeError::InvalidByte(u8::from_str_radix(bad_byte, 16)?),
            "odd" => DecodeError::OddLength,
            _ => return Err(format!("unknown status: {row}").into()),
        };
        let failure = DecodeFailure {
            partial: output,
            error: expected,
        };
        assert_eq!(validate(&input), Err(expected), "{row:?}");
        assert_eq!(expected.to_string(), *error, "{row:?}");
        assert_eq!(failure.to_string(), *error, "{row:?}");
        assert_eq!(decode(&input), Err(failure), "{row:?}");
    }
    Ok(())
}
