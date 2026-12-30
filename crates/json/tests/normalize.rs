//! Generic JSON normalization uses the same object and number rules as Go.
use go_compat_json::{
    decode::{Kind, MAX_NESTING_DEPTH, parse},
    marshal_sorted, normalize,
};

#[test]
fn normalized_bytes_match_go() -> Result<(), Box<dyn std::error::Error>> {
    let cases = if let Some(path) = std::env::var_os("GO_COMPAT_JSON_NORMALIZE_CASES") {
        std::fs::read_to_string(path)?
    } else {
        include_str!("fixtures/normalize.tsv").to_owned()
    };
    assert!(cases.lines().count() >= 24);
    for (index, row) in cases.lines().enumerate() {
        let (source, expected) = row.split_once('\t').ok_or(row)?;
        let source = hex::decode(source)?;
        let result = normalize(&source);
        if let Ok(node) = parse(&source) {
            assert_eq!(marshal_sorted(&node), result, "case {index}");
        }
        if expected == "-" {
            assert!(result.is_err(), "case {index}");
        } else {
            let normalized = result?;
            assert_eq!(hex::encode(&normalized), expected, "case {index}");
            assert_eq!(
                normalize(normalized.as_bytes())?,
                normalized,
                "case {index}"
            );
        }
    }
    Ok(())
}

#[test]
fn sorting_is_iterative_through_the_go_limit() -> Result<(), String> {
    let wrap = |inner: &str| {
        let n = MAX_NESTING_DEPTH / 2;
        format!(
            "{}{}{}",
            "[{\"b\":".repeat(n),
            inner,
            ",\"a\":0}]".repeat(n)
        )
    };
    let n = MAX_NESTING_DEPTH / 2;
    let expected = format!("{}-0{}", "[{\"a\":0,\"b\":".repeat(n), "}]".repeat(n));
    assert_eq!(normalize(wrap("-0.0").as_bytes())?, expected);
    assert!(normalize(wrap("[]").as_bytes()).is_err());
    Ok(())
}

#[test]
fn removing_a_member_keeps_go_number_and_object_order() -> Result<(), String> {
    let mut root =
        parse(br#"{"local":"a","route":{"z":1,"b":[-0,9007199254740993,1e-7],"\u007a":"<"}} "#)?;
    let Kind::Object(fields) = &mut root.kind else {
        return Err("expected object".into());
    };
    fields.retain(|(key, _)| key != "local");
    assert_eq!(
        marshal_sorted(&root)?,
        r#"{"route":{"b":[-0,9007199254740992,1e-7],"z":"\u003c"}}"#
    );
    Ok(())
}
