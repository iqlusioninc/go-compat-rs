//! Lossless Go strings carried in Rust strings.
//!
//! A Go string is an arbitrary byte sequence. [`from_go_bytes`] encodes
//! those bytes as valid Rust UTF-8. [`to_go_bytes`] restores the bytes,
//! and [`go_len`] counts them as Go does.
//!
//! The carrier keeps valid UTF-8 except for U+10FF80 through U+10FFFF.
//! It represents invalid bytes and the UTF-8 bytes of those reserved
//! characters as U+10FF00 plus the byte. Use [`canonical`] to encode
//! ordinary Rust text that may contain a reserved character.
//!
//! The decoding and text helpers take this encoded representation.
//! The library uses only core and alloc.
//!
//! ```rust
//! use go_compat_strings::{from_go_bytes, go_len, quote_bytes, to_go_bytes};
//!
//! let raw = b"a\xffb";
//! let encoded = from_go_bytes(raw);
//! assert_eq!(go_len(&encoded), 3);
//! assert_eq!(&*to_go_bytes(&encoded), raw);
//! assert_eq!(quote_bytes(raw), r#""a\xffb""#);
//! ```

#![no_std]

extern crate alloc;

use alloc::{borrow::Cow, string::String, vec::Vec};

mod categories;
mod fold;
mod upper;

/// Go `unicode.IsLetter` with Unicode 15.0.0 letter categories (L).
///
/// Go accepts letters from the five Letter categories. Combining marks
/// can be alphabetic in Rust while still falling outside those categories.
///
/// ```
/// use go_compat_strings::{is_letter, is_digit, is_space};
///
/// assert!(is_letter('東'));
/// assert!(!is_letter('\u{0345}'));
/// assert!(is_digit('९'));
/// assert!(!is_digit('Ⅷ'));
/// assert!(is_space('\u{a0}'));
/// ```
#[must_use]
pub fn is_letter(rune: char) -> bool {
    if rune.is_ascii() {
        return rune.is_ascii_alphabetic();
    }
    in_category(rune, categories::LETTER_RANGES)
}

/// Go `unicode.IsDigit` with Unicode 15.0.0 decimal digits (Nd).
///
/// Use this in place of `char::is_numeric` when matching Go. Roman numerals
/// and fractions are outside the decimal digit category.
#[must_use]
pub fn is_digit(rune: char) -> bool {
    if rune.is_ascii() {
        return rune.is_ascii_digit();
    }
    in_category(rune, categories::DIGIT_RANGES)
}

fn in_category(rune: char, ranges: &[(u32, u32)]) -> bool {
    let code = u32::from(rune);
    let i = ranges.partition_point(|&(_, end)| end < code);
    ranges.get(i).is_some_and(|&(start, _)| start <= code)
}

/// Go `unicode.ToUpper` with the Unicode 15 simple mapping.
///
/// A rune maps to one rune. For example, sharp S stays unchanged.
/// Invalid code points are returned unchanged.
#[must_use]
pub fn simple_upper(r: u32) -> u32 {
    if let Ok(ascii @ 0..=127) = u8::try_from(r) {
        return u32::from(ascii.to_ascii_uppercase());
    }
    let i = upper::SIMPLE_UPPER.partition_point(|&(_, end, _, _)| end < r);
    if let Some(&(start, _, step, delta)) = upper::SIMPLE_UPPER.get(i)
        && r >= start
        && (r - start).is_multiple_of(step)
    {
        return r.wrapping_add_signed(delta);
    }
    r
}

/// Go `strings.ToUpper` on raw Go string bytes.
///
/// Each invalid UTF-8 byte produces one U+FFFD replacement character.
/// The result is ordinary UTF-8, including any reserved carrier scalars.
///
/// ```
/// use go_compat_strings::uppercase_bytes;
///
/// assert_eq!(uppercase_bytes("Straße".as_bytes()), "STRAßE");
/// assert_eq!(uppercase_bytes(b"a\xe2\x82b"), "A��B");
/// ```
#[must_use]
pub fn uppercase_bytes(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len());
    for chunk in bytes.utf8_chunks() {
        output.extend(
            chunk
                .valid()
                .chars()
                .map(|c| char::from_u32(simple_upper(u32::from(c))).unwrap_or(c)),
        );
        output.extend(chunk.invalid().iter().map(|_| char::REPLACEMENT_CHARACTER));
    }
    output
}

/// Go `strings.ToUpper` acting on the lossless Go string carrier.
///
/// Both input and output use the representation from [`from_go_bytes`].
/// For raw bytes and a normal UTF-8 result, use [`uppercase_bytes`].
#[must_use]
pub fn to_uppercase(s: &str) -> Cow<'_, str> {
    if s.is_ascii() && !s.as_bytes().iter().any(u8::is_ascii_lowercase) {
        return Cow::Borrowed(s);
    }
    let output = uppercase_bytes(&to_go_bytes(s));
    Cow::Owned(from_go_vec(output.into_bytes()))
}

/// First char of the reserved set R. Byte `b` (`0x80..=0xFF`) is
/// `char::from_u32(R_BASE + b)`.
pub const R_BASE: u32 = 0x10_FF00;

/// The R char standing for byte `b` (`b >= 0x80`).
#[inline]
fn r_char(b: u8) -> char {
    char::from_u32(R_BASE + u32::from(b)).unwrap_or(char::REPLACEMENT_CHARACTER)
}

/// The byte an R char stands for, if `c` is in R.
#[inline]
#[must_use]
pub fn r_byte(c: char) -> Option<u8> {
    let v = u32::from(c);
    if (R_BASE + 0x80..=R_BASE + 0xFF).contains(&v) {
        u8::try_from(v - R_BASE).ok()
    } else {
        None
    }
}

/// True when `s` (valid UTF-8 bytes) contains a char in R: its UTF-8 is
/// `F4 8F BE xx` or `F4 8F BF xx`.
///
/// Nearly every string has no `F4` byte at all, so a byte scan for it
/// decides most calls. This runs on every `go_len`, `to_go_bytes` and
/// `from_go_vec`.
#[inline]
fn has_r_bytes(b: &[u8]) -> bool {
    if !b.contains(&0xF4) {
        return false;
    }
    let mut rest = b;
    while let Some(i) = rest.iter().position(|&x| x == 0xF4) {
        if let [0x8F, 0xBE | 0xBF, ..] = rest[i + 1..] {
            return true;
        }
        rest = &rest[i + 1..];
    }
    false
}

fn push_bytes_as_r(out: &mut String, bytes: &[u8]) {
    for &b in bytes {
        out.push(r_char(b));
    }
}

/// `E`: the Go form of the bytes `b` (lossless).
#[must_use]
pub fn from_go_bytes(b: &[u8]) -> Cow<'_, str> {
    if let Ok(s) = core::str::from_utf8(b)
        && !has_r_bytes(b)
    {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(b.len() + 8);
    for chunk in b.utf8_chunks() {
        for c in chunk.valid().chars() {
            if r_byte(c).is_some() {
                let mut buf = [0u8; 4];
                push_bytes_as_r(&mut out, c.encode_utf8(&mut buf).as_bytes());
            } else {
                out.push(c);
            }
        }
        push_bytes_as_r(&mut out, chunk.invalid());
    }
    Cow::Owned(out)
}

/// `E` on an owned buffer: reuses valid UTF-8 without reserved characters.
#[must_use]
pub fn from_go_vec(b: Vec<u8>) -> String {
    match String::from_utf8(b) {
        Ok(s) if !has_r_bytes(s.as_bytes()) => s,
        Ok(s) => from_go_bytes(s.as_bytes()).into_owned(),
        Err(e) => from_go_bytes(e.as_bytes()).into_owned(),
    }
}

/// `D`: the Go bytes of the Go form `s`.
#[must_use]
pub fn to_go_bytes(s: &str) -> Cow<'_, [u8]> {
    if !has_r_bytes(s.as_bytes()) {
        return Cow::Borrowed(s.as_bytes());
    }
    let mut out = Vec::with_capacity(s.len());
    for c in s.chars() {
        if let Some(b) = r_byte(c) {
            out.push(b);
        } else {
            let mut buf = [0u8; 4];
            out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
        }
    }
    Cow::Owned(out)
}

/// Go's `len(s)`: the byte length of `D(s)`.
#[must_use]
pub fn go_len(s: &str) -> usize {
    if !has_r_bytes(s.as_bytes()) {
        return s.len();
    }
    s.chars()
        .map(|c| if r_byte(c).is_some() { 1 } else { c.len_utf8() })
        .sum()
}

/// Whether the Go string is valid UTF-8 (Go's `utf8.ValidString`).
#[must_use]
pub fn is_valid_utf8(s: &str) -> bool {
    !has_r_bytes(s.as_bytes()) || core::str::from_utf8(&to_go_bytes(s)).is_ok()
}

/// Go's per-byte decoding of invalid UTF-8 (`utf8.DecodeRune` returns
/// `(RuneError, 1)`), mapping each invalid byte with `bad`, on the Go
/// bytes `b`. The result is returned in Go form.
fn map_invalid(b: &[u8], bad: &str) -> String {
    let mut out = String::with_capacity(b.len());
    for chunk in b.utf8_chunks() {
        out.push_str(&from_go_bytes(chunk.valid().as_bytes()));
        for _ in chunk.invalid() {
            out.push_str(bad);
        }
    }
    out
}

/// Go's `encoding/json` string encoding of invalid UTF-8 applied to text
/// built from Go forms: each invalid byte of `D(s)` becomes the six
/// characters `\ufffd` (`json.Marshal`, gogoproto `jsonpb`). Returned in
/// Go form (unchanged when `s` has no invalid bytes).
#[must_use]
pub fn json_escape_invalid(s: &str) -> Cow<'_, str> {
    if is_valid_utf8(s) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(map_invalid(&to_go_bytes(s), "\\ufffd"))
}

/// Each invalid byte of `D(s)` replaced by U+FFFD (what `json.Unmarshal`
/// of Go-marshalled text, `strings.ToValidUTF8`-per-byte, `[]rune(s)` and
/// `strings.Map` produce). Returned in Go form.
#[must_use]
pub fn lossy(s: &str) -> Cow<'_, str> {
    if is_valid_utf8(s) {
        return Cow::Borrowed(s);
    }
    Cow::Owned(map_invalid(&to_go_bytes(s), "\u{FFFD}"))
}

/// The Go form of a string read from text that Go would read as UTF-8
/// (JSON input): expands chars in R so that `D` restores them.
#[must_use]
pub fn canonical(s: &str) -> Cow<'_, str> {
    from_go_bytes(s.as_bytes())
}

/// Final Go bytes of JSON text built from Go forms with a Rust encoder:
/// `D`, with each invalid byte inside a JSON string escaped as Go's
/// `encoding/json` does (`\ufffd`).
#[must_use]
pub fn json_bytes(text: &str) -> Cow<'_, [u8]> {
    match json_escape_invalid(text) {
        Cow::Borrowed(t) => to_go_bytes(t),
        Cow::Owned(t) => Cow::Owned(to_go_bytes(&t).into_owned()),
    }
}

/// Go's `for _, r := range s` over the Go string: `Some(c)` for each valid
/// char, `None` for each invalid byte (Go's `RuneError` of width 1).
#[must_use]
pub fn runes(s: &str) -> Vec<Option<char>> {
    rune_iter(&to_go_bytes(s)).collect()
}

fn rune_iter(bytes: &[u8]) -> impl Iterator<Item = Option<char>> {
    bytes.utf8_chunks().flat_map(|chunk| {
        chunk
            .valid()
            .chars()
            .map(Some)
            .chain(core::iter::repeat_n(None, chunk.invalid().len()))
    })
}

/// Appends the valid char `c` to a Go form (a char in R is appended as
/// the R chars of its UTF-8 bytes).
pub fn push_char(out: &mut String, c: char) {
    if r_byte(c).is_some() {
        let mut buf = [0u8; 4];
        push_bytes_as_r(out, c.encode_utf8(&mut buf).as_bytes());
    } else {
        out.push(c);
    }
}

/// Go's `unicode.SimpleFold`.
#[must_use]
pub fn simple_fold(r: u32) -> u32 {
    match fold::SIMPLE_FOLD.binary_search_by_key(&r, |&(a, _)| a) {
        Ok(i) => fold::SIMPLE_FOLD[i].1,
        Err(_) => r,
    }
}

/// Go's `strings.EqualFold` on two Go strings (Go forms): Unicode simple
/// case folding, each invalid UTF-8 byte read as `RuneError` (so any two
/// invalid bytes are equal).
#[must_use]
pub fn equal_fold(s: &str, t: &str) -> bool {
    let rune = |r: Option<char>| r.map_or(0xFFFD, u32::from);
    let (left, right) = (to_go_bytes(s), to_go_bytes(t));
    let mut right = rune_iter(&right);
    for x in rune_iter(&left) {
        let Some(y) = right.next() else {
            return false;
        };
        let (mut sr, mut tr) = (rune(x), rune(y));
        if sr == tr {
            continue;
        }
        if tr < sr {
            core::mem::swap(&mut sr, &mut tr);
        }
        if tr < 0x80 {
            if (u32::from(b'A')..=u32::from(b'Z')).contains(&sr) && tr == sr + 32 {
                continue;
            }
            return false;
        }
        let mut f = simple_fold(sr);
        while f != sr && f < tr {
            f = simple_fold(f);
        }
        if f != tr {
            return false;
        }
    }
    right.next().is_none()
}

/// Go's `strconv.IsPrint`.
#[must_use]
pub fn is_print(c: char) -> bool {
    let r = u32::from(c);
    if r < 0x80 {
        return (0x20..0x7f).contains(&r);
    }
    let i = fold::PRINT_RANGES.partition_point(|&(_, hi)| hi < r);
    fold::PRINT_RANGES.get(i).is_some_and(|&(lo, _)| lo <= r)
}

/// Quote a string in the lossless representation using Go's strconv.Quote.
#[must_use]
pub fn quote(s: &str) -> String {
    quote_bytes(&to_go_bytes(s))
}

/// Apply Go's strconv.Quote directly to raw string bytes. Each invalid
/// byte is written as a hexadecimal escape. This also accepts ordinary
/// Rust strings via `str::as_bytes`, including the reserved code points.
#[must_use]
pub fn quote_bytes(bytes: &[u8]) -> String {
    use core::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() + 2);
    out.push('"');
    for chunk in bytes.utf8_chunks() {
        for c in chunk.valid().chars() {
            match c {
                '"' => out.push_str("\\\""),
                '\\' => out.push_str("\\\\"),
                c if is_print(c) => out.push(c),
                '\u{7}' => out.push_str("\\a"),
                '\u{8}' => out.push_str("\\b"),
                '\u{c}' => out.push_str("\\f"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                '\u{b}' => out.push_str("\\v"),
                c if u32::from(c) < 0x20 || c == '\u{7f}' => {
                    let _ = write!(out, "\\x{:02x}", u32::from(c));
                }
                c if u32::from(c) < 0x10000 => {
                    let _ = write!(out, "\\u{:04x}", u32::from(c));
                }
                c => {
                    let _ = write!(out, "\\U{:08x}", u32::from(c));
                }
            }
        }
        for &x in chunk.invalid() {
            let _ = write!(out, "\\x{x:02x}");
        }
    }
    out.push('"');
    out
}

/// Go's `strings.TrimSpace` emptiness test on a Go form (invalid bytes
/// and R chars are not space, like Go's `RuneError`).
#[must_use]
pub fn is_blank(s: &str) -> bool {
    trim_space(s).is_empty()
}

/// Go's `strings.TrimSpace` on the lossless Go string carrier.
///
/// For raw Go string bytes, use [`trim_space_bytes`].
#[must_use]
pub fn trim_space(s: &str) -> &str {
    s.trim_matches(is_space)
}

/// Go's `strings.TrimSpace` on raw Go string bytes.
///
/// The returned slice borrows the input and preserves every byte inside the
/// trimmed range, including malformed UTF-8. Invalid bytes decode as
/// `utf8.RuneError` in Go and therefore are never whitespace.
#[must_use]
pub fn trim_space_bytes(bytes: &[u8]) -> &[u8] {
    let mut start = None;
    let mut end = 0;
    let mut offset = 0;

    for chunk in bytes.utf8_chunks() {
        for rune in chunk.valid().chars() {
            let next = offset + rune.len_utf8();
            if !is_space(rune) {
                start.get_or_insert(offset);
                end = next;
            }
            offset = next;
        }

        let invalid = chunk.invalid();
        if !invalid.is_empty() {
            start.get_or_insert(offset);
            offset += invalid.len();
            end = offset;
        }
    }

    start.map_or(&bytes[bytes.len()..], |start| &bytes[start..end])
}

/// Go `unicode.IsSpace` with Unicode 15.0.0 white space (`White_Space`).
#[must_use]
pub fn is_space(rune: char) -> bool {
    matches!(
        rune,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{0085}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    fn roundtrip(b: &[u8]) {
        let s = from_go_bytes(b);
        assert_eq!(to_go_bytes(&s).as_ref(), b, "{b:x?}");
        assert_eq!(go_len(&s), b.len());
        assert_eq!(from_go_vec(b.to_vec()), s);
    }

    #[test]
    fn lossless() {
        for b in [
            &b""[..],
            b"abc",
            b"\xff",
            b"a\xffb\xfe",
            b"\xe2\x82",
            b"\xe2\x82\xac",
            b"\xf4\x8f\xbe\x80",
            b"\xf4\x8f\xbf\xbf\xff",
            b"\xf4\x8f\xbe",
            b"\xed\xa0\x80",
            b"\xc0\xaf",
            "é€😀".as_bytes(),
        ] {
            roundtrip(b);
        }
        for i in 0..=255u8 {
            for j in 0..=255u8 {
                roundtrip(&[i, j]);
                roundtrip(&[0xF4, 0x8F, i, j]);
            }
        }
    }

    /// Deterministic byte strings rich in R-char prefixes and invalid runs.
    fn samples() -> Vec<Vec<u8>> {
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        let pieces: [&[u8]; 9] = [
            b"a",
            b"celestia1",
            b"\xf4",
            b"\xf4\x8f",
            b"\xf4\x8f\xbe",
            b"\xf4\x8f\xbf\xbf",
            b"\xff",
            "\u{e9}\u{20ac}".as_bytes(),
            b"\x8f\xbe",
        ];
        (0..20_000)
            .map(|_| {
                let len = usize::try_from(next() % 12).unwrap_or(0);
                let mut bytes = Vec::new();
                for _ in 0..len {
                    let r = next();
                    if r % 4 == 0 {
                        bytes.push(u8::try_from(r >> 8 & 0xff).unwrap_or(0));
                    } else {
                        let i = usize::try_from(r >> 8).unwrap_or(0) % pieces.len();
                        bytes.extend_from_slice(pieces[i]);
                    }
                }
                bytes
            })
            .collect()
    }

    #[test]
    fn r_byte_scan_matches_the_windowed_definition() {
        let reference = |b: &[u8]| {
            b.windows(3)
                .any(|w| w[0] == 0xF4 && w[1] == 0x8F && (w[2] == 0xBE || w[2] == 0xBF))
        };
        for b in samples() {
            assert_eq!(has_r_bytes(&b), reference(&b), "{b:x?}");
            roundtrip(&b);
        }
    }

    #[test]
    fn valid_strings_unchanged() {
        assert!(matches!(
            from_go_bytes("moniker é".as_bytes()),
            Cow::Borrowed(_)
        ));
        assert_eq!(from_go_bytes(b"\xf4\x8f\xbf\xbf").chars().count(), 4);
        assert!(is_valid_utf8(&from_go_bytes(b"\xf4\x8f\xbf\xbf")));
        assert!(!is_valid_utf8(&from_go_bytes(b"\xff")));
    }

    #[test]
    fn equal_fold_like_go() {
        assert!(equal_fold("celestia1ABC", "CELESTIA1abc"));
        // Kelvin sign folds to k; invalid bytes are all RuneError.
        assert!(equal_fold("\u{212a}", "k"));
        assert!(equal_fold(
            &from_go_bytes(b"a\xff"),
            &from_go_bytes(b"A\xfe")
        ));
        assert!(!equal_fold(&from_go_bytes(b"a\xff"), "a\u{fffd}x"));
        assert!(equal_fold(&from_go_bytes(b"\xff"), "\u{fffd}"));
        assert!(!equal_fold("ab", "a"));
        assert_eq!(simple_fold(u32::from('A')), u32::from('a'));
    }

    #[test]
    fn quote_like_go() {
        // strconv.Quote("bad\xff") / of a control, non-printable and astral
        assert_eq!(quote(&from_go_bytes(b"bad\xff")), "\"bad\\xff\"");
        assert_eq!(
            quote("a\"\\\n\u{7f}é\u{200b}😀"),
            "\"a\\\"\\\\\\n\\x7fé\\u200b😀\""
        );
        assert!(is_print('é'));
        assert!(!is_print('\u{200b}'));
        assert!(!is_print('\u{a0}'));
    }

    #[test]
    fn go_json_and_lossy() {
        // Go: json.Marshal("a\xe2\x82b") == `"a��b"` (per byte).
        let s = from_go_bytes(b"a\xe2\x82b");
        assert_eq!(json_escape_invalid(&s), "a\\ufffd\\ufffdb");
        assert_eq!(lossy(&s), "a\u{FFFD}\u{FFFD}b");
        let t = format!("\"{s}\"");
        assert_eq!(json_bytes(&t).as_ref(), b"\"a\\ufffd\\ufffdb\"");
        let r = from_go_bytes(b"\xf4\x8f\xbf\xbf");
        assert_eq!(json_bytes(&r).as_ref(), b"\xf4\x8f\xbf\xbf");
    }
}
