//! Bit-for-bit conversions of run-time values recorded by Go on amd64.
use go_compat_gc::amd64::{f64_to_i64, f64_to_u64};
use std::error::Error;

#[test]
fn conversions_match_gc() -> Result<(), Box<dyn Error>> {
    let extra;
    let rows = if let Some(path) = std::env::var_os("GO_COMPAT_GC_CASES") {
        extra = std::fs::read_to_string(path)?;
        extra.as_str()
    } else {
        include_str!("fixtures/amd64.tsv")
    };
    let mut count = 0;
    for row in rows.lines().skip(1) {
        let mut fields = row.split('\t');
        let bits = u64::from_str_radix(fields.next().ok_or(row)?, 16)?;
        let value = f64::from_bits(bits);
        let signed: i64 = fields.next().ok_or(row)?.parse()?;
        let unsigned: u64 = fields.next().ok_or(row)?.parse()?;
        assert!(fields.next().is_none(), "{row}");
        assert_eq!(f64_to_i64(value), signed, "{row}");
        assert_eq!(f64_to_u64(value), unsigned, "{row}");
        count += 1;
    }
    assert!(count >= 70);
    Ok(())
}
