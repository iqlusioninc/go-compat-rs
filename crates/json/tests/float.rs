//! Exact bytes from Go's encoding/json on the same float64 bit patterns.
use go_compat_json::float64;
use std::error::Error;

fn compare(rows: &str) -> Result<(), Box<dyn Error>> {
    for row in rows.lines() {
        let (raw, expected) = row.split_once('\t').ok_or(row)?;
        let value = f64::from_bits(u64::from_str_radix(raw, 16)?);
        let result = float64(value);
        let text = (expected != "-").then_some(expected);
        assert_eq!(result.as_deref(), text, "binary64 {raw}");
    }
    Ok(())
}

#[test]
fn json_float_matches_go() -> Result<(), Box<dyn Error>> {
    let cases = include_str!("fixtures/float.tsv");
    assert_eq!(cases.lines().count(), 157);
    compare(cases)?;
    if let Some(path) = std::env::var_os("GO_COMPAT_JSON_FLOAT_CASES") {
        compare(&std::fs::read_to_string(path)?)?;
    }
    Ok(())
}
