//! Compare Go Unicode character predicates over all Rust scalar values.

use std::error::Error;

use go_compat_strings::{is_digit, is_letter};

#[test]
fn categories_match_go_for_every_scalar() -> Result<(), Box<dyn Error>> {
    let mut letters = vec![false; 0x11_0000];
    let mut digits = vec![false; 0x11_0000];
    for row in include_str!("fixtures/category-runes.tsv").lines().skip(1) {
        let mut fields = row.split('\t');
        let category = match fields.next() {
            Some("letter") => &mut letters,
            Some("digit") => &mut digits,
            _ => return Err("unknown category".into()),
        };
        let lo = usize::from_str_radix(fields.next().ok_or("missing start")?, 16)?;
        let hi = usize::from_str_radix(fields.next().ok_or("missing end")?, 16)?;
        let stride: usize = fields.next().ok_or("missing stride")?.parse()?;
        for cp in (lo..=hi).step_by(stride) {
            category[cp] = true;
        }
    }

    for (cp, (&letter, &digit)) in letters.iter().zip(&digits).enumerate() {
        if let Some(c) = char::from_u32(u32::try_from(cp)?) {
            assert_eq!(is_letter(c), letter, "letter U+{cp:04X}");
            assert_eq!(is_digit(c), digit, "digit U+{cp:04X}");
        }
    }
    Ok(())
}

#[test]
fn categories_use_go_unicode_version_and_definitions() {
    assert!(is_letter('\u{11f04}')); // Kawi letter, added in Unicode 15.0.
    assert!(!is_letter('\u{11380}')); // Tulu-Tigalari letter, added in Unicode 16.0.
    assert!(!is_letter('\u{0345}')); // Alphabetic combining mark.

    assert!(is_digit('9'));
    assert!(is_digit('٣'));
    assert!(is_digit('\u{1e4f0}')); // Nag Mundari digit, added in Unicode 15.0.
    assert!(!is_digit('\u{11bf0}')); // Sunuwar digit, added in Unicode 16.0.
    assert!(!is_digit('Ⅷ'));
    assert!(!is_digit('½'));
}
