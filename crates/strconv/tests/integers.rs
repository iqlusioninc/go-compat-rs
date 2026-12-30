//! Go strconv results, errors and quoting.

use go_compat_strconv::{
    ErrorKind, IntSize, NumError, Operation, atoi, parse_bool, parse_int, parse_uint,
};

type TestError = Box<dyn std::error::Error>;

#[test]
fn integers_match_go() -> Result<(), TestError> {
    let extra = std::env::var_os("GO_COMPAT_STRCONV_CASES")
        .map(std::fs::read_to_string)
        .transpose()?;
    let fixture = extra
        .as_deref()
        .unwrap_or(include_str!("fixtures/integers.tsv"));
    compare(fixture)
}

#[test]
fn booleans_match_go() -> Result<(), TestError> {
    compare(include_str!("fixtures/booleans.tsv"))
}

fn compare(fixture: &str) -> Result<(), TestError> {
    assert!(fixture.lines().count() > 1);
    for row in fixture.lines().skip(1) {
        let columns: Vec<_> = row.split('\t').collect();
        let [operation, bits, base, input_hex, value, status, diagnostic] = columns.as_slice()
        else {
            return Err(format!("invalid fixture row: {row}").into());
        };
        let bits = bits.parse()?;
        let base = base.parse()?;
        let (pairs, tail) = input_hex.as_bytes().as_chunks::<2>();
        assert!(tail.is_empty(), "{row}");
        let input = pairs
            .iter()
            .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
            .collect::<Result<Vec<_>, TestError>>()?;
        let kind = match *status {
            "ok" => None,
            "syntax" => Some(ErrorKind::Syntax),
            "range" => Some(ErrorKind::Range),
            "base" => Some(ErrorKind::InvalidBase(base)),
            "bit_size" => Some(ErrorKind::InvalidBitSize(bits)),
            _ => return Err(format!("invalid fixture status: {row}").into()),
        };
        let verify = |error: &dyn core::fmt::Display| {
            assert_eq!(error.to_string(), *diagnostic, "{row}");
        };
        match *operation {
            "ParseBool" => check(
                &parse_bool(&input),
                value.parse()?,
                Operation::ParseBool,
                &input,
                kind,
                verify,
            ),
            "ParseUint" => check(
                &parse_uint(&input, base, bits),
                value.parse()?,
                Operation::ParseUint,
                &input,
                kind,
                verify,
            ),
            "ParseInt" => check(
                &parse_int(&input, base, bits),
                value.parse()?,
                Operation::ParseInt,
                &input,
                kind,
                verify,
            ),
            "Atoi" => {
                let size = match bits {
                    32 => IntSize::Bits32,
                    64 => IntSize::Bits64,
                    _ => return Err(format!("invalid Atoi bit size: {bits}").into()),
                };
                check(
                    &atoi(&input, size),
                    value.parse()?,
                    Operation::Atoi,
                    &input,
                    kind,
                    verify,
                );
            }
            _ => return Err(format!("invalid fixture operation: {row}").into()),
        }
    }
    Ok(())
}

fn check<T: core::fmt::Debug + PartialEq>(
    result: &Result<T, NumError<'_, T>>,
    value: T,
    operation: Operation,
    input: &[u8],
    kind: Option<ErrorKind>,
    verify_diagnostic: impl FnOnce(&dyn core::fmt::Display),
) {
    if let Err(error) = result {
        verify_diagnostic(error);
    }
    let expected = match kind {
        Some(kind) => Err(NumError {
            operation,
            input,
            kind,
            value,
        }),
        None => Ok(value),
    };
    assert_eq!(result, &expected, "{operation}: {input:?}");
}
