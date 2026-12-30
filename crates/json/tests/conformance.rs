//! Check encoded JSON separately from handling arbitrary Go string bytes.

use std::borrow::Cow;

use go_compat_json::{Escaping, encode_string, escape_encoded, json_bytes, json_string};

#[test]
fn matches_go_strings_and_encoded_json() -> Result<(), Box<dyn std::error::Error>> {
    let mut counts = [0; 3];
    for row in include_str!("fixtures/go.tsv").lines() {
        let fields: Vec<_> = row.split('\t').collect();
        let [kind, input, expected] = fields.as_slice() else {
            return Err(row.into());
        };
        let bytes = hex::decode(input)?;
        if *kind == "compact" {
            assert_eq!(
                go_compat_json::compact(&bytes),
                hex::decode(expected)?,
                "{row}"
            );
            counts[2] += 1;
            continue;
        }
        let expected = String::from_utf8(hex::decode(expected)?)?;
        match *kind {
            "quote" => {
                let mut buf = b"x".to_vec();
                encode_string(&mut buf, &bytes);
                assert_eq!(&buf[1..], expected.as_bytes(), "{row}");
                let mut text = String::new();
                json_bytes(&mut text, &bytes, String::push);
                assert_eq!(text, expected, "{row}");
                if let Ok(s) = std::str::from_utf8(&bytes) {
                    text.clear();
                    json_string(&mut text, s);
                    assert_eq!(text, expected, "{row}");
                }
                let runes = bytes.utf8_chunks().flat_map(|chunk| {
                    chunk
                        .valid()
                        .chars()
                        .map(Some)
                        .chain(chunk.invalid().iter().map(|_| None))
                });
                text.clear();
                go_compat_json::json_runes(&mut text, runes, String::push);
                assert_eq!(text, expected, "{row}");
                counts[0] += 1;
            }
            "escape" => {
                let input = std::str::from_utf8(&bytes)?;
                let escaped = escape_encoded(input, Escaping::Go);
                assert_eq!(escaped, expected, "{row}");
                assert_eq!(escape_encoded(input.to_owned(), Escaping::Go), expected);
                assert_eq!(escape_encoded(escaped, Escaping::Go), expected);
                counts[1] += 1;
            }
            _ => return Err(row.into()),
        }
    }
    assert_eq!(counts, [267, 6, 5]);
    Ok(())
}

#[test]
fn event_attributes_preserve_line_separators_and_existing_escapes() {
    let s = "\"<&>\\u0026\u{2028}\u{2029}\"";
    let encoded = escape_encoded(s, Escaping::HtmlOnly);
    assert_eq!(encoded, "\"\\u003c\\u0026\\u003e\\u0026\u{2028}\u{2029}\"");
    let unchanged = escape_encoded(encoded.as_ref(), Escaping::HtmlOnly);
    assert!(matches!(unchanged, Cow::Borrowed(_)));
}

#[test]
fn callback_sees_only_unescaped_characters() {
    let mut text = String::new();
    json_bytes(&mut text, "én<\n\u{2028} ".as_bytes(), |out, c| {
        out.push(c.to_ascii_uppercase());
    });
    assert_eq!(text, "\"éN\\u003c\\n\\u2028 \"");
}
