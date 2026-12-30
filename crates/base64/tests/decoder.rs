//! Compare every decoder mode with Go `DecodeString`.

use go_compat_base64::{CorruptInputError, DecodeFailure, RAW_STD, RAW_URL, STD, URL};

#[test]
fn go_decode_string() -> Result<(), Box<dyn std::error::Error>> {
    for row in include_str!("fixtures/decode.tsv").lines() {
        let fields = row.split('\t').collect::<Vec<_>>();
        let [_, name, strict, source, partial, offset] = fields.as_slice() else {
            return Err(format!("bad fixture row {row}").into());
        };
        let mut encoding = match *name {
            "StdEncoding" => STD,
            "URLEncoding" => URL,
            "RawStdEncoding" => RAW_STD,
            "RawURLEncoding" => RAW_URL,
            _ => return Err(format!("unknown encoding {name}").into()),
        };
        if strict.parse::<bool>()? {
            encoding = encoding.strict();
        }
        let source = hex::decode(source)?;
        let partial = hex::decode(partial)?;
        let expected = if *offset == "-" {
            Ok(partial)
        } else {
            Err(DecodeFailure {
                partial,
                error: CorruptInputError(offset.parse()?),
            })
        };
        assert_eq!(encoding.decode(&source), expected, "{row}");
        let length = expected
            .as_ref()
            .map(Vec::len)
            .map_err(|failure| failure.error);
        assert_eq!(encoding.validate(&source), length, "{row}");
        if let Ok(len) = length {
            assert!(len <= encoding.decoded_len(source.len()), "{row}");
        }
    }
    Ok(())
}
