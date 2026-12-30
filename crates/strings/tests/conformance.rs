//! Compare string behavior with the recorded Go standard library.

use go_compat_strings::{
    canonical, equal_fold, from_go_bytes, from_go_vec, go_len, is_blank, is_print, is_valid_utf8,
    json_bytes, json_escape_invalid, lossy, push_char, quote, runes, simple_fold, simple_upper,
    to_go_bytes, to_uppercase, uppercase_bytes,
};
use std::error::Error;

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

fn hex_bytes(text: &str) -> TestResult<Vec<u8>> {
    let (chunks, remainder) = text.as_bytes().as_chunks::<2>();
    if !remainder.is_empty() {
        return Err("odd-length hexadecimal fixture".into());
    }
    chunks
        .iter()
        .map(|chunk| Ok(u8::from_str_radix(std::str::from_utf8(chunk)?, 16)?))
        .collect()
}

fn byte_case(fields: &[&str]) -> TestResult {
    let [
        input,
        valid,
        blank,
        quoted,
        replacement,
        invalid_escape,
        expected_runes,
        size,
    ] = fields
    else {
        return Err("malformed Go byte fixture row".into());
    };
    let bytes = hex_bytes(input)?;
    let value = from_go_bytes(&bytes);
    assert_eq!(go_len(&value), size.parse::<usize>()?, "{input}");
    assert_eq!(is_valid_utf8(&value), valid.parse::<bool>()?, "{input}");
    assert_eq!(is_blank(&value), blank.parse::<bool>()?, "{input}");
    assert_eq!(to_go_bytes(&value).as_ref(), bytes, "{input}");
    assert_eq!(from_go_vec(bytes.clone()), value, "{input}");
    assert_eq!(
        go_compat_strings::quote_bytes(&bytes).as_bytes(),
        hex_bytes(quoted)?,
        "{input}"
    );
    assert_eq!(
        to_go_bytes(&quote(&value)).as_ref(),
        hex_bytes(quoted)?,
        "{input}"
    );
    assert_eq!(
        to_go_bytes(&lossy(&value)).as_ref(),
        hex_bytes(replacement)?,
        "{input}"
    );
    let escaped = hex_bytes(invalid_escape)?;
    assert_eq!(
        to_go_bytes(&json_escape_invalid(&value)).as_ref(),
        escaped,
        "{input}"
    );
    assert_eq!(json_bytes(&value).as_ref(), escaped, "{input}");
    let decoded = expected_runes
        .split_terminator(',')
        .map(|rune| {
            if rune == "-" {
                return Ok(None);
            }
            Ok(Some(
                char::from_u32(u32::from_str_radix(rune, 16)?).ok_or("invalid fixture scalar")?,
            ))
        })
        .collect::<TestResult<Vec<_>>>()?;
    assert_eq!(runes(&value), decoded, "{input}");
    if let Ok(text) = std::str::from_utf8(&bytes) {
        assert_eq!(canonical(text), value, "{input}");
        let mut built = String::new();
        for scalar in text.chars() {
            push_char(&mut built, scalar);
        }
        assert_eq!(built, value, "{input}");
    }
    Ok(())
}

#[test]
fn string_semantics_match_go() -> TestResult {
    let cases = include_str!("fixtures/go.tsv");
    assert_eq!(cases.lines().count(), 82);
    assert_eq!(uppercase_bytes(&[]), "");
    assert_eq!(to_uppercase(""), "");
    for row in cases.lines() {
        let fields: Vec<_> = row.split('\t').collect();
        match fields.as_slice() {
            ["bytes", items @ ..] => byte_case(items)?,
            ["equal", left, right, equal] => {
                let left = hex_bytes(left)?;
                let right = hex_bytes(right)?;
                assert_eq!(
                    equal_fold(&from_go_bytes(&left), &from_go_bytes(&right)),
                    equal.parse::<bool>()?,
                    "{row}"
                );
            }
            ["rune", rune, folded, printable] => {
                let rune = u32::from_str_radix(rune, 16)?;
                assert_eq!(simple_fold(rune), u32::from_str_radix(folded, 16)?, "{row}");
                if let Some(scalar) = char::from_u32(rune) {
                    assert_eq!(is_print(scalar), printable.parse::<bool>()?, "{row}");
                }
            }
            ["upper", input, expected] => {
                let bytes = hex_bytes(input)?;
                assert_eq!(
                    uppercase_bytes(&bytes).as_bytes(),
                    hex_bytes(expected)?,
                    "{row}"
                );
                let value = from_go_bytes(&bytes);
                assert_eq!(
                    to_go_bytes(&to_uppercase(&value)).as_ref(),
                    hex_bytes(expected)?,
                    "{row}"
                );
            }
            _ => return Err(format!("unknown Go string fixture row {row:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn short_inputs_round_trip_and_observe_rune_boundaries() {
    for bits in 0..=u16::MAX {
        let bytes = bits.to_be_bytes();
        let carrier = from_go_bytes(&bytes);
        assert_eq!(to_go_bytes(&carrier).as_ref(), bytes);
        assert_eq!(go_len(&carrier), bytes.len());
        assert_eq!(is_valid_utf8(&carrier), std::str::from_utf8(&bytes).is_ok());
        assert!(equal_fold(&carrier, &lossy(&carrier)));
    }
    assert!(!equal_fold("", "x"));
    assert!(!equal_fold("x", ""));
    assert!(!equal_fold("k", "\u{212a}a"));
    assert!(!equal_fold("\u{212a}a", "k"));
}

#[test]
fn every_unicode_scalar_simple_upper_matches_go() -> TestResult {
    let mut expected = std::collections::BTreeMap::new();
    for row in include_str!("fixtures/upper-runes.tsv").lines().skip(1) {
        let (from, to) = row.split_once('\t').ok_or("malformed uppercase rune row")?;
        expected.insert(u32::from_str_radix(from, 16)?, u32::from_str_radix(to, 16)?);
    }
    for rune in 0..=0x10_FFFF {
        assert_eq!(
            simple_upper(rune),
            expected.get(&rune).copied().unwrap_or(rune),
            "U+{rune:04X}"
        );
    }
    Ok(())
}
