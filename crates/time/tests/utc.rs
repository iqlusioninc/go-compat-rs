//! Compare UTC layout handling with Go's time package.
use go_compat_time::{
    format_fixed_nanos, format_rfc3339, format_rfc3339_nano, go_time_string, parse_fixed_nanos,
    parse_rfc3339_nano,
};
use std::{error::Error, fs};

fn parsed(value: Option<(i64, i32)>) -> String {
    value.map_or_else(|| "-".to_owned(), |(s, n)| format!("{s}/{n}"))
}

fn check(rows: &str) -> Result<(usize, usize), Box<dyn Error>> {
    let (mut formats, mut parses) = (0, 0);
    for row in rows.lines() {
        let cells: Vec<_> = row.split('\t').collect();
        match cells.as_slice() {
            ["F", sec, ns, whole, nano, fixed, display] => {
                let (s, n) = (sec.parse()?, ns.parse()?);
                assert_eq!(format_rfc3339(s, n), *whole, "{row}");
                assert_eq!(format_rfc3339_nano(s, n), *nano, "{row}");
                assert_eq!(format_fixed_nanos(s, n), *fixed, "{row}");
                assert_eq!(go_time_string(s, n), *display, "{row}");
                formats += 1;
            }
            ["P", hex, nano, fixed] if hex.is_ascii() && hex.len() % 2 == 0 => {
                let input = (0..hex.len())
                    .step_by(2)
                    .map(|i| u8::from_str_radix(&hex[i..i + 2], 16))
                    .collect::<Result<Vec<_>, _>>()?;
                assert_eq!(parsed(parse_rfc3339_nano(&input)), *nano, "{row}");
                assert_eq!(parsed(parse_fixed_nanos(&input)), *fixed, "{row}");
                parses += 1;
            }
            _ => return Err(format!("malformed reference row {row:?}").into()),
        }
    }
    Ok((formats, parses))
}

#[test]
fn go_utc_layouts() -> Result<(), Box<dyn Error>> {
    assert_eq!(check(include_str!("fixtures/utc.tsv"))?, (25, 52));
    if let Some(path) = std::env::var_os("GO_COMPAT_UTC_CASES") {
        let extra = check(&fs::read_to_string(path)?)?;
        assert_eq!(extra.0, 146_122);
        assert_eq!(extra.1, 314_176);
    }
    Ok(())
}
