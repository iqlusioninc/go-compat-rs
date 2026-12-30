//! Compare typed struct dispatch and map lookup with encoding/json.
use go_compat_json::decode::{ascii_field_index, parse};
use go_compat_json::marshal_sorted;

#[test]
fn go_field_decisions() -> Result<(), Box<dyn std::error::Error>> {
    let cases = if let Some(path) = std::env::var_os("GO_COMPAT_JSON_FIELD_CASES") {
        std::fs::read_to_string(path)?
    } else {
        include_str!("fixtures/fields.tsv").to_owned()
    };
    assert!(cases.lines().count() >= 30);
    let fields = ["SIGN", "sign", "key", "port_ID", "forward"];
    for row in cases.lines() {
        let (mode, data) = row.split_once('\t').ok_or(row)?;
        let (source, expected) = data.split_once('\t').ok_or(row)?;
        let bytes = hex::decode(source)?;
        match mode {
            "field" => {
                let name = std::str::from_utf8(&bytes)?;
                let index = ascii_field_index(name, fields);
                let go = if expected == "-1" {
                    None
                } else {
                    Some(expected.parse::<usize>()?)
                };
                assert_eq!(index, go, "{name}");
            }
            "map" => {
                let value = parse(&bytes)?;
                let got = value.map_field("forward").map(marshal_sorted).transpose()?;
                assert_eq!(got.as_deref().unwrap_or("absent"), expected, "{row}");
            }
            _ => return Err("unknown field comparison".into()),
        }
    }
    Ok(())
}
