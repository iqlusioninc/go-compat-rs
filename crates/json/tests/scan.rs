//! Whole documents, streaming values and tree traversal against Go.
use go_compat_json::decode::{
    Kind, MAX_NESTING_DEPTH, Scanned, check_valid, first_value, parse, parse_first,
};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

fn render(source: &[u8], result: std::result::Result<Scanned, String>) -> String {
    match result {
        Ok(scanned) => format!("ok:{}", hex::encode(&source[scanned.span])),
        Err(err) => format!("err:{err}"),
    }
}

#[test]
fn scanners_match_go() -> Result {
    let cases = if let Some(path) = std::env::var_os("GO_COMPAT_JSON_SCAN_CASES") {
        std::fs::read_to_string(path)?
    } else {
        include_str!("fixtures/scan.tsv").to_owned()
    };
    assert!(cases.lines().count() >= 41);
    for (index, case) in cases.lines().enumerate() {
        let mut columns = case.split('\t');
        let src = hex::decode(columns.next().ok_or(case)?)?;
        let full = columns.next().ok_or(case)?;
        let first = columns.next().ok_or(case)?;
        let string = columns.next().ok_or(case)?;
        assert_eq!(render(&src, check_valid(&src)), full, "{index}: {case}");
        assert_eq!(render(&src, first_value(&src)), first, "{index}: {case}");
        for (tree, expected) in [(parse(&src), full), (parse_first(&src), first)] {
            match tree {
                Ok(value) => {
                    let bytes = &src[value.span.clone()];
                    assert_eq!(
                        format!("ok:{}", hex::encode(bytes)),
                        expected,
                        "{index}: {case}"
                    );
                    if let Kind::Number(number) = &value.kind {
                        assert_eq!(number.as_bytes(), bytes, "{index}: {case}");
                    }
                }
                Err(err) => assert_eq!(format!("err:{err}"), expected, "{index}: {case}"),
            }
        }
        if let Some(raw) = string.strip_prefix('+') {
            let parsed = parse(&src)?;
            let Kind::String(text) = &parsed.kind else {
                return Err(format!("expected string at {index}").into());
            };
            assert_eq!(hex::encode(text), raw, "{index}: {case}");
        }
    }
    Ok(())
}

#[test]
fn object_keeps_order_duplicate_keys_and_raw_number_spans() -> Result {
    let src = br#"  {"z":-0,"\u007A": 2e+30, "a":[true]} null"#;
    let parsed = parse_first(src)?;
    assert!(parse(src).is_err());
    let Kind::Object(fields) = &parsed.kind else {
        return Err("expected an object".into());
    };
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0].0, "z");
    assert_eq!(fields[1].0, "z");
    assert_eq!(fields[2].0, "a");
    assert_eq!(&src[fields[0].1.span.clone()], b"-0");
    assert_eq!(&src[fields[1].1.span.clone()], b"2e+30");
    assert_eq!(&src[fields[2].1.span.clone()], b"[true]");
    let mut names = Vec::new();
    assert!(!parsed.all(|value| {
        names.push(value.kind.type_name());
        names.len() < 4
    }));
    assert_eq!(names, ["object", "number", "number", "array"]);
    Ok(())
}

#[test]
fn nested_containers_share_one_limit() -> Result {
    let depth = MAX_NESTING_DEPTH / 2;
    let open = "[{\"a\":".repeat(depth);
    let close = "}]".repeat(depth);
    let source = format!("{open}0{close}");
    assert_eq!(check_valid(source.as_bytes())?.depth, 10_000);
    let parsed = parse(source.as_bytes())?;
    let mut count = 0;
    assert!(parsed.all(|_| {
        count += 1;
        true
    }));
    assert_eq!(count, MAX_NESTING_DEPTH + 1);
    assert!(parse(format!("{open}[]{close}").as_bytes()).is_err());
    Ok(())
}

#[test]
fn streaming_numbers_end_before_the_next_document() -> Result {
    for (stream, first, remaining) in [
        ("01", "0", "1"),
        ("1-2", "1", "-2"),
        ("  7.25e2-3.5", "7.25e2", "-3.5"),
        (" -0.0-0", "-0.0", "-0"),
    ] {
        let value = parse_first(stream.as_bytes())?;
        let Kind::Number(number) = &value.kind else {
            return Err("expected number".into());
        };
        assert_eq!(number, first);
        assert_eq!(&stream[value.span.clone()], first);
        assert_eq!(&stream[value.span.end..], remaining);
    }
    Ok(())
}
