//! Conformance tests for Go duration parsing and formatting.

use std::error::Error;

use go_compat_time::{go_duration_string, parse_duration, parse_duration_bytes};

const GO_VECTORS: &str = include_str!("fixtures/go.tsv");

#[test]
fn go_stdlib_duration_vectors_match() -> Result<(), Box<dyn Error>> {
    let mut quote_count = 0;
    let mut parse_count = 0;
    let mut string_count = 0;
    for (line_number, line) in GO_VECTORS.lines().enumerate() {
        let fields: Vec<_> = line.split('\t').collect();
        if fields.first() == Some(&"P") && fields.len() == 4 {
            parse_count += 1;
            let input = decode_hex(fields[1])?;
            let actual = parse_duration_bytes(&input);
            if let Ok(text) = std::str::from_utf8(&input) {
                assert_eq!(
                    parse_duration(text),
                    actual,
                    "line {} input {text:?}",
                    line_number + 1
                );
            }
            match fields[2] {
                "O" => {
                    let want = fields[3].parse::<i64>()?;
                    assert_eq!(
                        actual,
                        Ok(want),
                        "line {} bytes {input:02x?}",
                        line_number + 1
                    );
                }
                "E" => {
                    let want = String::from_utf8(decode_hex(fields[3])?)?;
                    assert_eq!(
                        actual,
                        Err(want),
                        "line {} bytes {input:02x?}",
                        line_number + 1
                    );
                }
                status => {
                    return Err(format!(
                        "line {} has unknown parse status {status:?}",
                        line_number + 1
                    )
                    .into());
                }
            }
        } else if fields.first() == Some(&"S") && fields.len() == 3 {
            string_count += 1;
            let input = fields[1].parse::<i64>()?;
            let want = String::from_utf8(decode_hex(fields[2])?)?;
            assert_eq!(
                go_duration_string(i128::from(input)),
                want,
                "line {} duration {input}",
                line_number + 1
            );
        } else if let ["Q", input, error] = fields.as_slice() {
            quote_count += 1;
            let value = go_compat_time::quote_parse_input(&decode_hex(input)?);
            assert_eq!(
                format!("parsing time {value}: day out of range").as_bytes(),
                decode_hex(error)?,
                "line {}",
                line_number + 1
            );
        } else {
            return Err(format!("line {} has malformed fixture row", line_number + 1).into());
        }
    }
    assert_eq!(parse_count, 80);
    assert_eq!(quote_count, 264);
    assert_eq!(string_count, 20, "Go Duration.String vector count changed");
    Ok(())
}

#[test]
fn formatter_clamps_wide_inputs_to_go_duration_range() {
    assert_eq!(
        go_duration_string(i128::MIN),
        go_duration_string(i128::from(i64::MIN))
    );
    assert_eq!(
        go_duration_string(i128::MAX),
        go_duration_string(i128::from(i64::MAX))
    );
}

fn decode_hex(input: &str) -> Result<Vec<u8>, Box<dyn Error>> {
    if !input.len().is_multiple_of(2) {
        return Err("hex field has odd length".into());
    }
    let (pairs, remainder) = input.as_bytes().as_chunks::<2>();
    let mut bytes = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let digits = std::str::from_utf8(pair)?;
        bytes.push(u8::from_str_radix(digits, 16)?);
    }
    if !remainder.is_empty() {
        return Err("hex field has a remainder".into());
    }
    Ok(bytes)
}
