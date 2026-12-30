//! URL component differential results from the Go standard library.

use go_compat_url::{EscapeError, path_escape, path_unescape, query_escape, query_unescape};
use std::borrow::Cow;

type TestError = Box<dyn std::error::Error>;

fn bytes(raw: &str) -> Result<Vec<u8>, TestError> {
    let (pairs, tail) = raw.as_bytes().as_chunks::<2>();
    assert!(tail.is_empty(), "odd fixture hex: {raw}");
    pairs
        .iter()
        .map(|pair| Ok(u8::from_str_radix(std::str::from_utf8(pair)?, 16)?))
        .collect()
}

#[test]
fn url_components_match_go() -> Result<(), TestError> {
    check(include_str!("fixtures/components.tsv"), 538)?;
    if let Some(path) = std::env::var_os("GO_COMPAT_URL_CASES") {
        check(&std::fs::read_to_string(path)?, 65_536)?;
    }
    Ok(())
}

fn check(rows: &str, expected_rows: usize) -> Result<(), TestError> {
    assert_eq!(rows.lines().count(), expected_rows + 1);
    for row in rows.lines().skip(1) {
        let columns: Vec<_> = row.split('\t').collect();
        let [
            input,
            path,
            query,
            unescaped_path,
            unescaped_query,
            bad,
            diagnostic,
        ] = columns.as_slice()
        else {
            return Err(format!("invalid fixture row: {row}").into());
        };
        let input = bytes(input)?;
        for (actual, expected) in [(path_escape(&input), *path), (query_escape(&input), *query)] {
            assert_eq!(actual, expected, "{row:?}");
            assert_eq!(
                matches!(actual, Cow::Borrowed(_)),
                input == expected.as_bytes(),
                "{row:?}"
            );
        }

        let path = path_unescape(&input);
        let query = query_unescape(&input);
        if bad.is_empty() {
            assert_eq!(*diagnostic, "-", "{row:?}");
            for (actual, expected) in [(path, unescaped_path), (query, unescaped_query)] {
                let actual = actual.map_err(|error| error.to_string())?;
                let expected = bytes(expected)?;
                assert_eq!(actual.as_ref(), expected, "{row:?}");
                assert_eq!(
                    matches!(actual, Cow::Borrowed(_)),
                    input == expected,
                    "{row:?}"
                );
            }
        } else {
            let bad = bytes(bad)?;
            let expected = EscapeError { bytes: &bad };
            assert_eq!(path, Err(expected), "{row:?}");
            assert_eq!(query, Err(expected), "{row:?}");
            assert_eq!(expected.to_string(), *diagnostic, "{row:?}");
        }
    }
    Ok(())
}
