//! `SetString` compatibility against the pinned Go standard library.

use go_compat_big::{Base, ScanError, parse_bounded, parse_go_big_int};

const VECTORS: &str = include_str!("fixtures/set-string.tsv");

#[test]
fn go_set_string() -> Result<(), Box<dyn std::error::Error>> {
    assert_eq!(VECTORS.lines().count(), 52);
    let extra;
    let rows = if let Some(path) = std::env::var_os("GO_COMPAT_BIG_CASES") {
        extra = std::fs::read_to_string(path)?;
        extra.as_str()
    } else {
        VECTORS
    };
    for (index, row) in rows.lines().skip(1).enumerate() {
        let line = index + 2;
        let columns: Vec<_> = row.split('\t').collect();
        let [base, input_hex, limit, unbounded, bounded] = columns.as_slice() else {
            return Err(format!("invalid conformance row {line}").into());
        };
        let base = match *base {
            "0" => Base::Auto,
            "10" => Base::Ten,
            other => return Err(format!("unknown base {other} on row {line}").into()),
        };
        let (pairs, trailing) = input_hex.as_bytes().as_chunks::<2>();
        assert!(trailing.is_empty(), "invalid input hex on row {line}");
        let input = pairs
            .iter()
            .map(|pair| u8::from_str_radix(std::str::from_utf8(pair)?, 16).map_err(Into::into))
            .collect::<Result<Vec<_>, Box<dyn std::error::Error>>>()?;

        let actual = parse_go_big_int(&input, base).map(|value| value.to_string());
        let expected = (*unbounded != "syntax").then_some(*unbounded);
        assert_eq!(actual.as_deref(), expected, "SetString on row {line}");

        let actual = parse_bounded(&input, base, limit.parse()?).map(|value| value.to_string());
        let expected = match *bounded {
            "syntax" => Err(ScanError::Syntax),
            "too_long" => Err(ScanError::TooLong),
            value => Ok(value),
        };
        assert_eq!(
            actual.as_deref().map_err(|error| *error),
            expected,
            "bounded SetString on row {line}"
        );
    }
    Ok(())
}
