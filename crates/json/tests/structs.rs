//! Compare the projection used at the host boundary with encoding/json.

use go_compat_json::structure::{Fail, Struct, Type, read};

const ITEM: Type = Type::Struct(&Struct {
    name: "main.Item",
    fields: &[("label", Type::String), ("count", Type::Uint32)],
});
const MESSAGE: Type = Type::Struct(&Struct {
    name: "main.Message",
    fields: &[
        ("account", Type::Pointer(&ITEM)),
        ("enabled", Type::Bool),
        ("limit", Type::Uint64),
        ("sequence", Type::QuotedUint64),
        ("items", Type::List(&ITEM)),
        ("data", Type::Bytes),
        ("custom", Type::Raw),
    ],
});

#[test]
fn compare_go_struct_reads_and_error_context() -> Result<(), String> {
    compare(include_str!("fixtures/structs.tsv"), &MESSAGE, 47)
}

fn compare(cases: &str, schema: &Type, count: usize) -> Result<(), String> {
    assert_eq!(cases.lines().count(), count);
    for line in cases.lines() {
        let mut parts = line.splitn(3, '\t');
        let input = parts.next().ok_or("missing input")?;
        let kind = parts.next().ok_or("missing status")?;
        let expected = parts.next().ok_or("missing result")?;
        let result = read(input.as_bytes(), schema).map_err(Fail::into_text);
        match kind {
            "ok" => {
                let wanted = serde_json::from_str::<serde_json::Value>(expected)
                    .map_err(|e| e.to_string())?;
                assert_eq!(result, Ok(wanted), "{input}");
            }
            "err" => assert_eq!(result, Err(expected.to_owned()), "{input}"),
            _ => return Err("unknown status".into()),
        }
    }
    Ok(())
}

#[test]
fn compare_custom_method_reads() -> Result<(), String> {
    fn code(value: &str) -> go_compat_json::structure::Result<serde_json::Value> {
        if value == "reject" {
            return Err(Fail::Error("rejected code".to_owned().into()));
        }
        Ok(format!("code:{value}").into())
    }

    const REQUEST: Type = Type::Struct(&Struct {
        name: "main.Request",
        fields: &[
            ("enabled", Type::Bool),
            ("code", Type::TextMethod("main.Code", code)),
            ("rows", Type::Array(&ITEM)),
        ],
    });
    compare(include_str!("fixtures/struct-methods.tsv"), &REQUEST, 16)
}

#[test]
fn deeply_nested_unknown_values_do_not_drive_the_schema_walk() -> Result<(), Fail> {
    let json = format!(
        r#"{{"skip":{}0{},"limit":42}}"#,
        "[".repeat(9_999),
        "]".repeat(9_999)
    );
    assert_eq!(read(json.as_bytes(), &MESSAGE)?["limit"], 42);
    Ok(())
}

// Go immediately returns a malformed inner literal error. A later custom
// unmarshaler must not run. A valid string with the wrong type is saved.
#[test]
fn quoted_literal_failure_controls_later_custom_methods() {
    fn fail(_: &mut serde_json::Value) -> Result<(), Fail> {
        Err(Fail::Panic("reached the next method"))
    }
    const REQUEST: Type = Type::Struct(&Struct {
        name: "test.Request",
        fields: &[
            ("sequence", Type::QuotedUint64),
            (
                "after",
                Type::Checked(
                    &Struct {
                        name: "test.After",
                        fields: &[],
                    },
                    fail,
                ),
            ),
        ],
    });
    let malformed = br#"{"sequence":"\"","after":{}}"#;
    let error = read(malformed, &REQUEST).err().map(Fail::into_text);
    assert!(
        error
            .as_deref()
            .is_some_and(|s| s.starts_with("json: invalid use of ,string"))
    );
    let valid = br#"{"sequence":"\"ok\"","after":{}}"#;
    assert_eq!(
        read(valid, &REQUEST),
        Err(Fail::Panic("reached the next method"))
    );
}

#[test]
fn apostrophe_escape_is_only_accepted_in_the_inner_literal() {
    assert!(go_compat_json::decode::parse(br#""\'""#).is_err());
}
