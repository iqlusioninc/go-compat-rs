//! Alphabet selection, partial results, padding and strict decoding.

use go_compat_base64::{CorruptInputError, DecodeFailure, RAW_STD, RAW_URL, STD, URL};

#[test]
fn decoding_selects_alphabet_and_padding_independently() {
    let bytes = vec![251, 255];
    assert_eq!(STD.decode(b"+/8="), Ok(bytes.clone()));
    assert_eq!(URL.decode(b"-_8="), Ok(bytes.clone()));
    assert_eq!(RAW_STD.decode(b"+/8"), Ok(bytes.clone()));
    assert_eq!(RAW_URL.decode(b"-_8"), Ok(bytes));
    assert_eq!(STD.validate(b"-_8="), Err(CorruptInputError(0)));
    assert_eq!(URL.validate(b"+/8="), Err(CorruptInputError(0)));
    assert_eq!(STD.validate(b"AA"), Err(CorruptInputError(0)));
    assert_eq!(RAW_STD.validate(b"AA="), Err(CorruptInputError(2)));
    assert_eq!(RAW_STD.validate(b"A\n"), Err(CorruptInputError(1)));
}

#[test]
fn strict_rejects_the_final_group_before_reporting_trailing_data() {
    let input = b"Zm9vZh=\r\n=\n!";
    assert_eq!(
        STD.decode(input),
        Err(DecodeFailure {
            partial: b"foof".to_vec(),
            error: CorruptInputError(11)
        })
    );
    assert_eq!(
        STD.strict().decode(input),
        Err(DecodeFailure {
            partial: b"foo".to_vec(),
            error: CorruptInputError(9)
        })
    );
    assert_eq!(RAW_STD.strict().validate(b"Zh"), Err(CorruptInputError(0)));
    assert_eq!(
        RAW_STD.strict().validate(b"Zh\n"),
        Err(CorruptInputError(1))
    );
    assert_eq!(STD.strict().validate(b"Zg=\r\n=\n"), Ok(1));
}

#[test]
fn append_counts_offsets_from_input_and_retains_the_prefix() {
    let mut buf = b"prefix".to_vec();
    assert_eq!(
        URL.append_decode(&mut buf, b"Zm9v\r\nZg=\n!"),
        Err(CorruptInputError(9))
    );
    assert_eq!(&buf, b"prefixfoo");
    assert_eq!(
        CorruptInputError(9).to_string(),
        "illegal base64 data at input byte 9"
    );
    assert_eq!(URL.append_decode(&mut buf, b"\nYmFy"), Ok(()));
    assert_eq!(&buf, b"prefixfoobar");
}
