//! Go byte slices can be JSON strings, numeric arrays or null.
use go_compat_json::decode::{bytes_value, parse};

#[test]
fn byte_slices_match_go_including_error_offsets() -> Result<(), Box<dyn std::error::Error>> {
    let cases = if let Some(path) = std::env::var_os("GO_COMPAT_JSON_BYTES_CASES") {
        std::fs::read_to_string(path)?
    } else {
        include_str!("fixtures/bytes.tsv").to_owned()
    };
    assert!(cases.lines().count() >= 39);
    for (index, row) in cases.lines().enumerate() {
        let (input, expected) = row.split_once('\t').ok_or(row)?;
        let raw = hex::decode(input)?;
        let decoded = parse(&raw)?;
        let got = match bytes_value(&decoded) {
            Ok(Some(bytes)) => format!("ok\t0x{}", hex::encode(bytes)),
            Ok(None) => "nil\t-".to_owned(),
            Err(error) => format!("err\t{}", hex::encode(error)),
        };
        assert_eq!(got, expected, "case {index}: {input}");
    }
    Ok(())
}
