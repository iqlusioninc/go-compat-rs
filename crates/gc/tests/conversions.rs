//! Run both Go targets' reference conversions on the same Rust machine.
use go_compat_gc::{amd64, arm64};
use std::error::Error;

#[test]
fn conversions_match_amd64() -> Result<(), Box<dyn Error>> {
    check(
        "GO_COMPAT_GC_CASES",
        include_str!("fixtures/amd64.tsv"),
        amd64::f64_to_i64,
        amd64::f64_to_u64,
    )
}

#[test]
fn conversions_match_arm64() -> Result<(), Box<dyn Error>> {
    check(
        "GO_COMPAT_GC_ARM64_CASES",
        include_str!("fixtures/arm64.tsv"),
        arm64::f64_to_i64,
        arm64::f64_to_u64,
    )
}

fn check(
    variable: &str,
    fixture: &str,
    convert_signed: fn(f64) -> i64,
    convert_unsigned: fn(f64) -> u64,
) -> Result<(), Box<dyn Error>> {
    let extra;
    let rows = if let Some(path) = std::env::var_os(variable) {
        extra = std::fs::read_to_string(path)?;
        extra.as_str()
    } else {
        fixture
    };
    let mut count = 0;
    for row in rows.lines().skip(1) {
        let mut fields = row.split('\t');
        let bits = u64::from_str_radix(fields.next().ok_or(row)?, 16)?;
        let value = f64::from_bits(bits);
        let signed: i64 = fields.next().ok_or(row)?.parse()?;
        let unsigned: u64 = fields.next().ok_or(row)?.parse()?;
        assert!(fields.next().is_none(), "{row}");
        assert_eq!(convert_signed(value), signed, "{row}");
        assert_eq!(convert_unsigned(value), unsigned, "{row}");
        count += 1;
    }
    assert!(count >= 70);
    Ok(())
}
