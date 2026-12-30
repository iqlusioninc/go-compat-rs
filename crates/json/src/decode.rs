//! Decode Go `encoding/json` v1 documents without recursive descent.
//!
//! Use [`parse`] for a whole document or [`parse_first`] for a streaming
//! decoder. Both preserve number text, duplicate members and source spans.
//! The scanner counts arrays and objects together. Tree construction,
//! [`Value::all`] and destruction all use explicit stacks.

mod bytes;
pub use bytes::{bytes_value, decode_base64_std};

use alloc::{
    borrow::ToOwned,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::ops::Range;

/// Go `encoding/json` `maxNestingDepth`: the 10 001st open array or object
/// fails with `exceeded max depth`.
pub const MAX_NESTING_DEPTH: usize = 10_000;

/// Go's `quoteChar` for scanner errors.
fn quote_char(c: u8) -> String {
    match c {
        b'\'' => "'\\''".into(),
        b'"' => "'\"'".into(),
        _ => {
            let s = match c {
                0x07 => "\\a".into(),
                0x08 => "\\b".into(),
                0x0c => "\\f".into(),
                b'\n' => "\\n".into(),
                b'\r' => "\\r".into(),
                b'\t' => "\\t".into(),
                0x0b => "\\v".into(),
                b'\\' => "\\\\".into(),
                0..0x20 | 0x7f => format!("\\x{c:02x}"),
                0x80..=0xa0 | 0xad => format!("\\u{:04x}", u32::from(c)),
                _ => char::from(c).to_string(),
            };
            format!("'{s}'")
        }
    }
}

fn syntax(c: u8, ctx: &str) -> String {
    format!("invalid character {} {ctx}", quote_char(c))
}

/// `checkValid`'s error at the end of the input.
pub const UNEXPECTED_END: &str = "unexpected end of JSON input";

fn ws(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

#[derive(Clone, Copy)]
enum Ctx {
    Top,
    ObjKey,
    ObjVal,
    Arr,
}

struct Scan<'a> {
    s: &'a [u8],
    i: usize,
    depth: usize,
    /// The scan failed because the input ended.
    hit_end: bool,
}

/// Validate the whole inner literal passed to Go's unquoteBytes.
/// Surrounding whitespace is part of that value.
#[must_use]
pub fn inner_string(s: &[u8]) -> bool {
    let mut scan = Scan {
        s,
        i: 0,
        depth: 0,
        hit_end: false,
    };
    scan.next() == Ok(b'"') && scan.string::<true>().is_ok() && scan.i == s.len()
}

impl Scan<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn skip_ws(&mut self) {
        while self.peek().is_some_and(ws) {
            self.i += 1;
        }
    }

    fn next(&mut self) -> Result<u8, String> {
        let Some(c) = self.peek() else {
            self.hit_end = true;
            return Err(UNEXPECTED_END.to_owned());
        };
        self.i += 1;
        Ok(c)
    }

    /// The next byte inside a token (a literal, an escape, a number after
    /// its sign, point or exponent mark). Go's `checkValid` ends its scan
    /// by stepping one space (`scanner.eof`), and a space is an error in
    /// those states, so the end of the input here is `invalid character
    /// ' '` with the state's context, not [`UNEXPECTED_END`].
    fn next_in(&mut self, ctx: &str) -> Result<u8, String> {
        if self.peek().is_none() {
            self.hit_end = true;
            return Err(syntax(b' ', ctx));
        }
        self.next()
    }

    /// Scans one value with an explicit stack of open containers, failing
    /// like Go's scanner when the 10 001st container opens.
    fn value(&mut self) -> Result<(), String> {
        let mut open: Vec<u8> = Vec::new();
        loop {
            self.skip_ws();
            let c = self.next()?;
            match c {
                b'{' | b'[' => {
                    if open.len() >= MAX_NESTING_DEPTH {
                        return Err(syntax(c, "exceeded max depth"));
                    }
                    self.depth = self.depth.max(open.len() + 1);
                    self.skip_ws();
                    if c == b'[' {
                        if self.peek() == Some(b']') {
                            self.i += 1;
                        } else {
                            open.push(b'[');
                            continue;
                        }
                    } else if self.peek() == Some(b'}') {
                        self.i += 1;
                    } else {
                        self.object_key()?;
                        open.push(b'{');
                        continue;
                    }
                }
                b'"' => self.string::<false>()?,
                b'-' | b'0'..=b'9' => self.number(c)?,
                b't' => self.literal(b"rue", "true")?,
                b'f' => self.literal(b"alse", "false")?,
                b'n' => self.literal(b"ull", "null")?,
                _ => return Err(syntax(c, "looking for beginning of value")),
            }
            // A value ended: close the containers that end with it.
            loop {
                match open.last() {
                    None => return Ok(()),
                    Some(b'[') => {
                        if self.end_value(Ctx::Arr)? != Some(b']') {
                            break;
                        }
                    }
                    Some(_) => {
                        if self.end_value(Ctx::ObjVal)? != Some(b'}') {
                            self.object_key()?;
                            break;
                        }
                    }
                }
                open.pop();
            }
        }
    }

    /// An object key and its colon.
    fn object_key(&mut self) -> Result<(), String> {
        self.skip_ws();
        let c = self.next()?;
        if c != b'"' {
            return Err(syntax(c, "looking for beginning of object key string"));
        }
        self.string::<false>()?;
        self.end_value(Ctx::ObjKey).map(|_| ())
    }

    fn end_value(&mut self, ctx: Ctx) -> Result<Option<u8>, String> {
        self.skip_ws();
        let Some(c) = self.peek() else {
            if matches!(ctx, Ctx::Top) {
                return Ok(None);
            }
            self.hit_end = true;
            return Err(UNEXPECTED_END.into());
        };
        let want: &[u8] = match ctx {
            Ctx::Top => b"",
            Ctx::ObjKey => b":",
            Ctx::ObjVal => b",}",
            Ctx::Arr => b",]",
        };
        if want.contains(&c) {
            self.i += 1;
            return Ok(Some(c));
        }
        Err(syntax(
            c,
            match ctx {
                Ctx::Top => "after top-level value",
                Ctx::ObjKey => "after object key",
                Ctx::ObjVal => "after object key:value pair",
                Ctx::Arr => "after array element",
            },
        ))
    }

    /// The rest of a string literal (any byte from 0x20 up is accepted,
    /// valid UTF-8 or not).
    fn string<const INNER: bool>(&mut self) -> Result<(), String> {
        loop {
            let c = self.next()?;
            match c {
                b'"' => return Ok(()),
                b'\\' => {
                    let e = self.next_in("in string escape code")?;
                    match e {
                        // Go unquoteBytes accepts an escaped apostrophe in the
                        // already decoded string. Ordinary JSON does not.
                        b'\'' if INNER => {}
                        b'b' | b'f' | b'n' | b'r' | b't' | b'\\' | b'/' | b'"' => {}
                        b'u' => {
                            for _ in 0..4 {
                                let h = self.next_in("in \\u hexadecimal character escape")?;
                                if !h.is_ascii_hexdigit() {
                                    return Err(syntax(h, "in \\u hexadecimal character escape"));
                                }
                            }
                        }
                        _ => return Err(syntax(e, "in string escape code")),
                    }
                }
                0..0x20 => return Err(syntax(c, "in string literal")),
                _ => {}
            }
        }
    }

    fn digits(&mut self) {
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.i += 1;
        }
    }

    fn number(&mut self, first: u8) -> Result<(), String> {
        let mut c = first;
        if c == b'-' {
            c = self.next_in("in numeric literal")?;
            if !c.is_ascii_digit() {
                return Err(syntax(c, "in numeric literal"));
            }
        }
        if c != b'0' {
            self.digits();
        }
        if self.peek() == Some(b'.') {
            self.i += 1;
            let d = self.next_in("after decimal point in numeric literal")?;
            if !d.is_ascii_digit() {
                return Err(syntax(d, "after decimal point in numeric literal"));
            }
            self.digits();
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.i += 1;
            let mut d = self.next_in("in exponent of numeric literal")?;
            if d == b'+' || d == b'-' {
                d = self.next_in("in exponent of numeric literal")?;
            }
            if !d.is_ascii_digit() {
                return Err(syntax(d, "in exponent of numeric literal"));
            }
            self.digits();
        }
        Ok(())
    }

    fn literal(&mut self, rest: &[u8], name: &str) -> Result<(), String> {
        for &want in rest {
            // The context is text for the error only. Build it on the
            // failure path, not for each character of a valid literal.
            let ctx = || format!("in literal {name} (expecting {})", quote_char(want));
            if self.peek().is_none() {
                return self.next_in(&ctx()).map(|_| ());
            }
            let c = self.next()?;
            if c != want {
                return Err(syntax(c, &ctx()));
            }
        }
        Ok(())
    }
}

/// A scanned value: where it is and how deeply it nests.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scanned {
    /// The value's bytes (no surrounding whitespace).
    pub span: Range<usize>,
    /// The deepest nesting of arrays and objects (0 for a scalar).
    pub depth: usize,
}

/// `json.Unmarshal`'s `checkValid`: `b` holds exactly one value (and
/// whitespace), nested at most [`MAX_NESTING_DEPTH`] levels.
///
/// # Errors
/// Returns the Go syntax error for invalid, incomplete or trailing input.
pub fn check_valid(b: &[u8]) -> Result<Scanned, String> {
    let mut sc = Scan {
        s: b,
        i: 0,
        depth: 0,
        hit_end: false,
    };
    sc.skip_ws();
    let start = sc.i;
    sc.value()?;
    let end = sc.i;
    sc.end_value(Ctx::Top)?;
    Ok(Scanned {
        span: start..end,
        depth: sc.depth,
    })
}

/// `json.Decoder.Decode` of the first value of `b` (what follows it is not
/// read): `EOF` for an empty (or all-whitespace) input, `unexpected EOF`
/// for a truncated value, the scanner's error otherwise.
///
/// # Errors
/// Returns the streaming decoder error when the first value is missing, malformed or incomplete.
pub fn first_value(b: &[u8]) -> Result<Scanned, String> {
    let mut sc = Scan {
        s: b,
        i: 0,
        depth: 0,
        hit_end: false,
    };
    sc.skip_ws();
    if sc.peek().is_none() {
        return Err("EOF".into());
    }
    let start = sc.i;
    match sc.value() {
        Ok(()) => Ok(Scanned {
            span: start..sc.i,
            depth: sc.depth,
        }),
        // `json.Decoder` reports the end of the input whatever was cut
        // short (`io.ErrUnexpectedEOF`).
        Err(_) if sc.hit_end => Err("unexpected EOF".into()),
        Err(e) => Err(e),
    }
}

fn getu4(s: &[u8]) -> Option<u32> {
    if s.len() < 6 || s[0] != b'\\' || s[1] != b'u' {
        return None;
    }
    let mut r = 0u32;
    for &c in &s[2..6] {
        r = r * 16 + char::from(c).to_digit(16)?;
    }
    Some(r)
}

/// Go `unquote` of a string literal the scanner accepted (quotes
/// included): escapes decoded, a valid surrogate pair joined, a lone
/// surrogate and each invalid UTF-8 byte replaced by U+FFFD.
#[must_use]
pub fn unquote(raw: &[u8]) -> String {
    let s = raw.get(1..raw.len().saturating_sub(1)).unwrap_or_default();
    let mut out = String::with_capacity(s.len());
    let mut r = 0;
    while r < s.len() {
        let c = s[r];
        if c == b'\\' {
            let e = s.get(r + 1).copied().unwrap_or_default();
            r += 2;
            out.push(match e {
                b'b' => '\u{8}',
                b'f' => '\u{c}',
                b'n' => '\n',
                b'r' => '\r',
                b't' => '\t',
                b'u' => {
                    let rr = getu4(&s[r - 2..]).unwrap_or(0xfffd);
                    r += 4;
                    if (0xd800..0xe000).contains(&rr) {
                        match getu4(&s[r..]) {
                            Some(rr1)
                                if (0xd800..0xdc00).contains(&rr)
                                    && (0xdc00..0xe000).contains(&rr1) =>
                            {
                                r += 6;
                                char::from_u32(0x10000 + ((rr - 0xd800) << 10) + (rr1 - 0xdc00))
                                    .unwrap_or('\u{fffd}')
                            }
                            _ => '\u{fffd}',
                        }
                    } else {
                        char::from_u32(rr).unwrap_or('\u{fffd}')
                    }
                }
                other => char::from(other),
            });
            continue;
        }
        if c < 0x80 {
            out.push(char::from(c));
            r += 1;
            continue;
        }
        // `utf8.DecodeRune`: the longest valid prefix, else one byte.
        let n = match c {
            0xc2..=0xdf => 2,
            0xe0..=0xef => 3,
            0xf0..=0xf4 => 4,
            _ => 0,
        };
        if let Some(ch) = s
            .get(r..r + n)
            .filter(|_| n > 0)
            .and_then(|b| core::str::from_utf8(b).ok())
        {
            out.push_str(ch);
            r += n;
        } else {
            out.push('\u{fffd}');
            r += 1;
        }
    }
    out
}

/// Compare a decoded key with an ASCII Go struct field name or JSON tag.
/// Only long s and the Kelvin sign share a Unicode simple fold with
/// ASCII. Generic map keys instead require an exact match.
#[must_use]
pub fn matches_ascii_field(key: &str, tag: &str) -> bool {
    if key.is_ascii() {
        return key.eq_ignore_ascii_case(tag);
    }
    tag.is_ascii()
        && key
            .chars()
            .map(|ch| match ch {
                'ſ' => 's',
                'K' => 'k',
                other => other.to_ascii_lowercase(),
            })
            .eq(tag.chars().map(|ch| ch.to_ascii_lowercase()))
}

/// Select the field in Go declaration order for a struct with ASCII tags.
/// Exact matches win even when an earlier tag also matches after folding.
/// Supply only fields visible to the JSON decoder.
#[must_use]
pub fn ascii_field_index<'a>(key: &str, names: impl IntoIterator<Item = &'a str>) -> Option<usize> {
    let mut folded = None;
    for (index, tag) in names.into_iter().enumerate() {
        if key == tag {
            return Some(index);
        }
        if folded.is_none() && matches_ascii_field(key, tag) {
            folded = Some(index);
        }
    }
    folded
}

/// A decoded JSON value with its position in the input.
#[derive(Debug)]
pub struct Value {
    /// The value.
    pub kind: Kind,
    /// Its bytes in the input.
    pub span: Range<usize>,
}

/// A JSON value. Objects keep every member in input order, duplicates
/// included (Go decodes them one after the other).
#[derive(Debug)]
pub enum Kind {
    /// `null`.
    Null,
    /// `true` / `false`.
    Bool(bool),
    /// A number literal as written.
    Number(String),
    /// A string, unquoted.
    String(String),
    /// An array.
    Array(Vec<Value>),
    /// An object.
    Object(Vec<(String, Value)>),
}

impl Kind {
    /// Go's type mismatch when the JSON type cannot be decoded into
    /// the given Go type. Numeric overflow includes the literal separately.
    #[must_use]
    pub fn unmarshal_error(&self, target: &str) -> String {
        format!(
            "json: cannot unmarshal {} into Go value of type {target}",
            self.type_name()
        )
    }

    /// The JSON type name Go's `UnmarshalTypeError` reports.
    #[must_use]
    pub fn type_name(&self) -> &'static str {
        match self {
            Self::Null => "null",
            Self::Bool(_) => "bool",
            Self::Number(_) => "number",
            Self::String(_) => "string",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
        }
    }
}

impl Value {
    /// Look up a single exact key as in Go's `map[string]any`. The last
    /// match wins, including an explicit [`Kind::Null`]. Return `None`
    /// if the key is absent or decoding the whole map would fail, even
    /// for a number in an overwritten member. This scans the tree once
    /// per lookup and is intended for single-key routing decisions.
    #[must_use]
    pub fn map_field(&self, key: &str) -> Option<&Self> {
        let Kind::Object(fields) = &self.kind else {
            return None;
        };
        let (_, field) = fields.iter().rev().find(|(name, _)| name == key)?;
        self.all(|value| match &value.kind {
            Kind::Number(text) => text.parse().is_ok_and(f64::is_finite),
            _ => true,
        })
        .then_some(field)
    }

    fn take_children(&mut self, out: &mut Vec<Value>) {
        match &mut self.kind {
            Kind::Array(items) => out.append(items),
            Kind::Object(members) => out.extend(members.drain(..).map(|(_, v)| v)),
            _ => {}
        }
    }

    /// Calls `f` on this value and every value nested in it (pre-order,
    /// without recursion). Stops at the first `false`.
    pub fn all(&self, mut f: impl FnMut(&Value) -> bool) -> bool {
        let mut stack: Vec<&Value> = vec![self];
        while let Some(v) = stack.pop() {
            if !f(v) {
                return false;
            }
            match &v.kind {
                Kind::Array(items) => stack.extend(items.iter().rev()),
                Kind::Object(members) => stack.extend(members.iter().rev().map(|(_, v)| v)),
                _ => {}
            }
        }
        true
    }
}

impl Drop for Value {
    fn drop(&mut self) {
        let mut stack = Vec::new();
        self.take_children(&mut stack);
        while let Some(mut v) = stack.pop() {
            v.take_children(&mut stack);
        }
    }
}

enum Frame {
    Arr(usize, Vec<Value>),
    Obj(usize, Vec<(String, Value)>, String),
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while b.get(i).copied().is_some_and(ws) {
        i += 1;
    }
    i
}

/// The end of the string literal at `i` (a scanned input).
fn string_end(b: &[u8], mut i: usize) -> usize {
    i += 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    i
}

/// Builds the tree of a value the scanner accepted.
#[expect(
    clippy::too_many_lines,
    reason = "the token state machine keeps its stack operations together"
)]
fn build(b: &[u8], span: Range<usize>) -> Value {
    // A streaming decoder can stop in the middle of a run of number
    // characters. Keep the original offsets and hide the unread suffix.
    let b = &b[..span.end];
    let mut stack: Vec<Frame> = Vec::new();
    let mut i = span.start;
    loop {
        i = skip_ws(b, i);
        let start = i;
        let mut done = match b.get(i).copied().unwrap_or(b'n') {
            b'[' => {
                i = skip_ws(b, i + 1);
                if b.get(i) == Some(&b']') {
                    i += 1;
                    Value {
                        kind: Kind::Array(Vec::new()),
                        span: start..i,
                    }
                } else {
                    stack.push(Frame::Arr(start, Vec::new()));
                    continue;
                }
            }
            b'{' => {
                i = skip_ws(b, i + 1);
                if b.get(i) == Some(&b'}') {
                    i += 1;
                    Value {
                        kind: Kind::Object(Vec::new()),
                        span: start..i,
                    }
                } else {
                    let e = string_end(b, i);
                    let key = unquote(&b[i..e]);
                    i = skip_ws(b, e) + 1; // ':'
                    stack.push(Frame::Obj(start, Vec::new(), key));
                    continue;
                }
            }
            b'"' => {
                i = string_end(b, i);
                Value {
                    kind: Kind::String(unquote(&b[start..i])),
                    span: start..i,
                }
            }
            b't' => {
                i += 4;
                Value {
                    kind: Kind::Bool(true),
                    span: start..i,
                }
            }
            b'f' => {
                i += 5;
                Value {
                    kind: Kind::Bool(false),
                    span: start..i,
                }
            }
            b'n' => {
                i += 4;
                Value {
                    kind: Kind::Null,
                    span: start..i,
                }
            }
            _ => {
                while b
                    .get(i)
                    .is_some_and(|c| matches!(c, b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9'))
                {
                    i += 1;
                }
                Value {
                    kind: Kind::Number(String::from_utf8_lossy(&b[start..i]).into_owned()),
                    span: start..i,
                }
            }
        };
        // Attach the finished value; close the containers it ends.
        loop {
            let Some(frame) = stack.last_mut() else {
                return done;
            };
            i = skip_ws(b, i);
            let close = b.get(i).copied().unwrap_or(b',');
            i += 1;
            match frame {
                Frame::Arr(_, items) => items.push(done),
                Frame::Obj(_, members, key) => members.push((core::mem::take(key), done)),
            }
            if close == b',' {
                if let Some(Frame::Obj(_, _, key)) = stack.last_mut() {
                    let ks = skip_ws(b, i);
                    let e = string_end(b, ks);
                    *key = unquote(&b[ks..e]);
                    i = skip_ws(b, e) + 1; // ':'
                }
                break;
            }
            done = match stack.pop() {
                Some(Frame::Arr(s, items)) => Value {
                    kind: Kind::Array(items),
                    span: s..i,
                },
                Some(Frame::Obj(s, members, _)) => Value {
                    kind: Kind::Object(members),
                    span: s..i,
                },
                None => unreachable!("a frame was just attached to"),
            };
        }
    }
}

/// `json.Unmarshal`'s view of `b`: the value tree after [`check_valid`].
///
/// # Errors
/// Returns the syntax error from [`check_valid`].
pub fn parse(b: &[u8]) -> Result<Value, String> {
    let sc = check_valid(b)?;
    Ok(build(b, sc.span))
}

/// `json.Decoder.Decode`'s view of `b`: the tree of [`first_value`].
///
/// # Errors
/// Returns the streaming decoder error from [`first_value`].
pub fn parse_first(b: &[u8]) -> Result<Value, String> {
    let sc = first_value(b)?;
    Ok(build(b, sc.span))
}
