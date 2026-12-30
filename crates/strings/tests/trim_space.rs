//! Compare raw byte trimming with the Go 1.26.10 strings package.

use std::error::Error;

use go_compat_strings::{
    from_go_bytes, is_blank, is_space, to_go_bytes, trim_space, trim_space_bytes,
};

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

#[test]
fn raw_trim_space_matches_go() -> TestResult {
    let fixture = include_str!("fixtures/trimspace.tsv");
    let mut count = 0;
    for line in fixture.lines() {
        let (input, expected) = line.split_once('\t').ok_or("malformed fixture row")?;
        let input = hex_bytes(input)?;
        let (expected, n) = expected.split_once('\t').ok_or("missing length")?;
        let expected = hex_bytes(expected)?;
        assert_eq!(expected.len(), n.parse::<usize>()?);
        assert_eq!(trim_space_bytes(&input), expected, "{line}");
        assert_eq!(trim_space_bytes(&expected), expected, "{line}");
        let carrier = from_go_bytes(&input);
        assert_eq!(is_blank(&carrier), expected.is_empty());
        assert_eq!(
            to_go_bytes(trim_space(&carrier)).as_ref(),
            expected,
            "{line}"
        );
        count += 1;
    }
    assert_eq!(count, 272);
    Ok(())
}

#[test]
fn trims_the_same_unicode_scalars_as_go() -> TestResult {
    let expected = include_str!("fixtures/space-runes.tsv")
        .lines()
        .map(|s| u32::from_str_radix(s, 16))
        .collect::<Result<Vec<_>, _>>()?;
    assert_eq!(expected.len(), 25);
    let mut text = Vec::new();
    let mut bytes = Vec::new();
    for c in (0..=0x10_ffff).filter_map(char::from_u32) {
        let mut buffer = [0; 4];
        let s = c.encode_utf8(&mut buffer);
        assert_eq!(
            is_space(c),
            expected.binary_search(&u32::from(c)).is_ok(),
            "{c:?}"
        );
        if trim_space(s).is_empty() {
            text.push(u32::from(c));
        }
        if trim_space_bytes(s.as_bytes()).is_empty() {
            bytes.push(u32::from(c));
        }
    }
    assert_eq!(text, expected);
    assert_eq!(bytes, expected);
    Ok(())
}
