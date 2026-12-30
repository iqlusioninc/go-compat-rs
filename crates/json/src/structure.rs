//! Project JSON onto a fixed Go struct schema.
//!
//! The decoder preserves the order of duplicate members, the backing arrays
//! of reused slices, and Go's distinction between recoverable type errors
//! and method failures.
//! The schema is trusted, finite, and acyclic. Only its fields are visited
//! recursively. The wire parser processes unknown values iteratively.

use alloc::{
    borrow::ToOwned,
    boxed::Box,
    format,
    string::{String, ToString},
    vec,
    vec::Vec,
};
use core::fmt;

use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use go_compat_strings::quote_bytes;

use crate::decode::{self, Kind, Value};

/// A type in Go.
#[derive(Clone, Copy)]
pub enum Type {
    /// Go string.
    String,
    /// `[]byte`
    Bytes,
    /// Go boolean.
    Bool,
    /// Unsigned 32-bit integer.
    Uint32,
    /// Unsigned 64-bit integer.
    Uint64,
    /// With the option `string`.
    QuotedUint64,
    /// `json.RawMessage`, which is given back like bytes.
    Raw,
    /// A named type with a custom method that decodes a fresh string.
    ///
    /// Unset values project to null. An explicit null passes an empty string
    /// to the method. A non-string, non-null input fails before it runs.
    TextMethod(&'static str, TextMethod),
    /// An enumeration that takes these texts only, and its name in errors.
    OneOf(&'static str, &'static [&'static str]),
    /// An inline value whose duplicate members merge.
    Struct(&'static Struct),
    /// A struct with a method that reads it on its own and then checks it.
    Checked(&'static Struct, Check),
    /// An optional value, cleared by an explicit null.
    Pointer(&'static Type),
    /// A slice that reuses the previous backing array.
    List(&'static Type),
    /// A slice with a method that reads a new list each time.
    Array(&'static Type),
}

/// Projects a custom string-backed value after decoding the string.
///
/// The method runs for each matching member. Its error stops the enclosing
/// read immediately, even when an earlier field saved a type error.
pub type TextMethod = fn(&str) -> Result<serde_json::Value>;

/// A custom unmarshaler invoked after reading a fresh value.
pub type Check = fn(&mut serde_json::Value) -> Result<()>;

/// A named Go struct with fixed ASCII field tags.
pub struct Struct {
    /// With its package. An anonymous one has no fields.
    pub name: &'static str,
    /// Fields in declaration order for folded name matches.
    pub fields: Fields,
}

/// A static list of JSON tag and Go type pairs.
pub type Fields = &'static [(&'static str, Type)];

/// Why something cannot be read.
#[derive(Debug, PartialEq)]
pub enum Fail {
    /// A decoding error reported to the caller.
    Error(Error),
    /// A host method that would panic in Go. The adapter chooses how to handle it.
    Panic(&'static str),
}

/// Go error details before adding the enclosing field context.
#[derive(Debug, PartialEq)]
pub enum Error {
    /// A syntax error or a method-specific diagnostic.
    Text(String),
    /// `UnmarshalTypeError`
    Type {
        /// The JSON type or literal.
        value: String,
        /// The expected Go type.
        kind: String,
        /// The innermost struct's short name.
        name: &'static str,
        /// Field names from the outermost struct in order.
        path: Vec<&'static str>,
    },
}

impl From<String> for Error {
    fn from(text: String) -> Self {
        Self::Text(text)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, kind, name, path) = match self {
            Self::Text(text) => return f.write_str(text),
            Self::Type {
                value,
                kind,
                name,
                path,
            } => (value, kind, name, path),
        };
        write!(f, "json: cannot unmarshal {value} into Go ")?;
        if name.is_empty() && path.is_empty() {
            write!(f, "value of type {kind}")
        } else {
            write!(f, "struct field {name}.{} of type {kind}", path.join("."))
        }
    }
}

/// The result of a struct read or a custom method.
pub type Result<T> = core::result::Result<T, Fail>;

impl Fail {
    /// Render the diagnostic provided to the host.
    #[must_use]
    pub fn into_text(self) -> String {
        match self {
            Self::Error(error) => error.to_string(),
            Self::Panic(text) => text.into(),
        }
    }
}

/// A Go value.
enum Read {
    /// Projected form of a primitive or a value with a custom method.
    Plain(serde_json::Value),
    /// The slice is shorter than its array if a shorter list was read into it.
    Bytes {
        array: Vec<u8>,
        len: usize,
        is_nil: bool,
    },
    /// Lists also retain the backing array across shorter reads.
    List {
        array: Vec<Read>,
        len: usize,
    },
    Struct(Vec<Read>),
    Pointer(Option<Box<Read>>),
}

/// The innermost struct and enclosing fields used in error messages.
struct Place {
    name: &'static str,
    path: Vec<&'static str>,
    /// The first error after which Go goes on.
    error: Option<Error>,
}

/// Decode into a fresh Go value and project it to JSON for a host adapter.
///
/// Fields include their default values. Nil pointers, nil byte slices and
/// unset text method values become `null`. Other byte slices are base64. A nil
/// list is projected as an empty list.
///
/// # Errors
///
/// Returns the first saved type error unless a decoding method stops the
/// read immediately. A callback can also request a host panic via [`Fail`].
pub fn read(json: &[u8], as_a: &Type) -> Result<serde_json::Value> {
    let value = decode::parse(json).map_err(|e| Fail::Error(e.into()))?;
    read_new(json, &value, as_a)
}

fn read_new(json: &[u8], value: &Value, as_a: &Type) -> Result<serde_json::Value> {
    Ok(parse_new(json, value, as_a)?.written(as_a))
}

fn parse_new(json: &[u8], value: &Value, as_a: &Type) -> Result<Read> {
    let mut place = Place {
        name: "",
        path: vec![],
        error: None,
    };
    let mut new = as_a.zero();
    if let Err(fail) = new.read(json, value, as_a, &mut place) {
        return Err(match fail {
            Fail::Error(error) => Fail::Error(place.around(error)),
            panic @ Fail::Panic(_) => panic,
        });
    }
    match place.error {
        Some(error) => Err(Fail::Error(error)),
        None => Ok(new),
    }
}

impl Type {
    fn zero(&self) -> Read {
        match self {
            Self::String | Self::OneOf(..) => Read::Plain("".into()),
            Self::Bytes | Self::Raw => Read::nil(),
            Self::Bool => Read::Plain(false.into()),
            Self::Uint32 | Self::Uint64 | Self::QuotedUint64 => Read::Plain(0.into()),
            Self::TextMethod(..) => Read::Plain(serde_json::Value::Null),
            Self::Struct(of) => Read::Struct(of.fields.iter().map(|(_, of)| of.zero()).collect()),
            Self::Checked(of, _) => Read::Plain(Self::Struct(of).zero().written(&Self::Struct(of))),
            Self::Pointer(_) => Read::Pointer(None),
            Self::List(_) | Self::Array(_) => Read::List {
                array: vec![],
                len: 0,
            },
        }
    }

    fn name(&self) -> String {
        match self {
            Self::String | Self::OneOf(..) => "string".into(),
            Self::Bytes | Self::Raw => "[]uint8".into(),
            Self::Bool => "bool".into(),
            Self::Uint32 => "uint32".into(),
            Self::Uint64 | Self::QuotedUint64 => "uint64".to_owned(),
            Self::TextMethod(name, _) => (*name).into(),
            Self::Struct(of) | Self::Checked(of, _) => of.name.into(),
            Self::Pointer(of) => of.name(),
            Self::List(of) | Self::Array(of) => format!("[]{}", of.name()),
        }
    }
}

fn read_fields(
    json: &[u8],
    members: &[(String, Value)],
    as_a: &Struct,
    fields: &mut [Read],
    place: &mut Place,
) -> Result<()> {
    for (name, value) in members {
        let tags = as_a.fields.iter().map(|(tag, _)| *tag);
        let found = decode::ascii_field_index(name, tags);
        let Some((index, field)) = found.and_then(|i| Some((i, fields.get_mut(i)?))) else {
            continue;
        };
        let (name, kind) = &as_a.fields[index];
        let outer = core::mem::replace(&mut place.name, short(as_a.name));
        place.path.push(name);
        field.read(json, value, kind, place)?;
        place.path.pop();
        place.name = outer;
    }
    Ok(())
}

fn short(name: &'static str) -> &'static str {
    name.rsplit_once('.').map_or("", |(_, name)| name)
}

impl Place {
    /// Add the caller context to an error from a custom method.
    fn around(&self, mut error: Error) -> Error {
        if let Error::Type { name, path, .. } = &mut error
            && !self.path.is_empty()
        {
            *name = self.name;
            path.splice(0..0, self.path.iter().copied());
        }
        error
    }

    /// Keeps an error with which Go goes on.
    fn save(&mut self, error: impl Into<Error>) {
        if self.error.is_none() {
            self.error = Some(self.around(error.into()));
        }
    }

    /// Keeps an `UnmarshalTypeError`.
    fn wrong(&mut self, value: &str, kind: &str) {
        self.save(Error::Type {
            value: value.into(),
            kind: kind.into(),
            name: "",
            path: vec![],
        });
    }
}

/// The text that a method reads first, which can be `null`.
fn read_text(json: &[u8], value: &Value) -> Result<String> {
    let text = read_new(json, value, &Type::String)?;
    Ok(text.as_str().unwrap_or_default().to_owned())
}

impl Read {
    fn nil() -> Self {
        Self::Bytes {
            array: vec![],
            len: 0,
            is_nil: true,
        }
    }

    fn bytes(array: Vec<u8>) -> Self {
        Self::Bytes {
            len: array.len(),
            array,
            is_nil: false,
        }
    }

    fn written(self, as_a: &Type) -> serde_json::Value {
        match (self, as_a) {
            (Self::Plain(value), _) => value,
            (
                Self::Bytes {
                    is_nil: false,
                    array,
                    len,
                },
                _,
            ) => BASE64.encode(&array[..len]).into(),
            (Self::List { array, len }, Type::List(of) | Type::Array(of)) => array
                .into_iter()
                .take(len)
                .map(|item| item.written(of))
                .collect(),
            (Self::Struct(values), Type::Struct(of)) => {
                let fields = of.fields.iter().zip(values);
                let written = fields.map(|((name, of), value)| ((*name).into(), value.written(of)));
                serde_json::Value::Object(written.collect())
            }
            (Self::Pointer(Some(value)), Type::Pointer(of)) => value.written(of),
            _ => serde_json::Value::Null,
        }
    }

    fn read(&mut self, json: &[u8], value: &Value, kind: &Type, place: &mut Place) -> Result<()> {
        // These have methods, which see `null` as well. Go stops at their errors.
        match kind {
            Type::Raw => {
                *self = Self::bytes(json[value.span.clone()].to_vec());
                return Ok(());
            }
            Type::TextMethod(_, method) => {
                let text = read_text(json, value)?;
                *self = Self::Plain(method(&text)?);
                return Ok(());
            }
            Type::OneOf(name, texts) => {
                let text = read_text(json, value)?;
                if !texts.contains(&text.as_str()) {
                    return Err(Fail::Error(format!("invalid {name} '{text}'").into()));
                }
                *self = Self::Plain(text.into());
                return Ok(());
            }
            Type::Checked(of, check) => {
                let mut new = read_new(json, value, &Type::Struct(of))?;
                check(&mut new)?;
                *self = Self::Plain(new);
                return Ok(());
            }
            Type::Array(of) => {
                *self = parse_new(json, value, &Type::List(of))?;
                return Ok(());
            }
            _ => {}
        }
        self.read_field(json, value, kind, place)
    }

    fn read_field(
        &mut self,
        json: &[u8],
        value: &Value,
        kind: &Type,
        place: &mut Place,
    ) -> Result<()> {
        if let Kind::Null = value.kind {
            if let Type::Bytes | Type::Pointer(_) | Type::List(_) = kind {
                *self = kind.zero();
            }
            return Ok(());
        }
        match (self, &value.kind, kind) {
            (Self::Pointer(to), _, Type::Pointer(of)) => {
                to.get_or_insert_with(|| Box::new(of.zero()))
                    .read(json, value, of, place)?;
            }
            (Self::Struct(fields), Kind::Object(members), Type::Struct(of)) => {
                read_fields(json, members, of, fields, place)?;
            }
            (this, Kind::String(text), Type::String) => *this = Self::Plain(text.as_str().into()),
            (this, Kind::Bool(is_set), Type::Bool) => *this = Self::Plain((*is_set).into()),
            (this, Kind::String(text), Type::Bytes) => {
                match decode::decode_base64_std(text.as_bytes()) {
                    Ok(bytes) => *this = Self::bytes(bytes),
                    Err(at) => place.save(format!("illegal base64 data at input byte {at}")),
                }
            }
            (this, Kind::Number(number), Type::Uint32 | Type::Uint64) => {
                this.read_number(number, kind, place);
            }
            (this, Kind::String(text), Type::QuotedUint64) => {
                let wrong = || {
                    let kind = kind.name();
                    let text = quote_bytes(text.as_bytes());
                    format!(
                        "json: invalid use of ,string struct tag, trying to unmarshal {text} \
                         into {kind}"
                    )
                };
                match text.as_bytes().first() {
                    Some(b'-' | b'0'..=b'9') => this.read_number(text, kind, place),
                    _ if text == "null" => {}
                    // A malformed inner string terminates literalStore,
                    // even if decoding already saved another type error.
                    Some(b'"') if decode::inner_string(text.as_bytes()) => {
                        place.wrong("string", &kind.name());
                    }
                    None | Some(b'n' | b't' | b'f') => place.save(wrong()),
                    Some(_) => return Err(Fail::Error(wrong().into())),
                }
            }
            (_, _, Type::QuotedUint64) => place.save(
                "json: invalid use of ,string struct tag, trying to unmarshal unquoted value into \
                 uint64"
                    .to_owned(),
            ),
            (Self::Bytes { array, len, is_nil }, Kind::Array(items), _) => {
                for (i, item) in items.iter().enumerate() {
                    if i == array.len() {
                        array.push(0);
                    }
                    // Of what was there before, `null` keeps a byte.
                    match &item.kind {
                        Kind::Null => {}
                        Kind::Number(number) => match number.parse() {
                            Ok(byte) => array[i] = byte,
                            Err(_) => place.wrong(&format!("number {number}"), "uint8"),
                        },
                        other => place.wrong(other.type_name(), "uint8"),
                    }
                }
                if items.is_empty() {
                    array.clear();
                }
                (*len, *is_nil) = (items.len(), false);
            }
            (Self::List { array, len }, Kind::Array(items), Type::List(of)) => {
                for (i, item) in items.iter().enumerate() {
                    if i == array.len() {
                        array.push(of.zero());
                    }
                    array[i].read(json, item, of, place)?;
                }
                if items.is_empty() {
                    array.clear();
                }
                *len = items.len();
            }
            (_, other, _) => place.wrong(other.type_name(), &kind.name()),
        }
        Ok(())
    }

    fn read_number(&mut self, number: &str, kind: &Type, place: &mut Place) {
        let is_in_range = |n: &u64| !matches!(kind, Type::Uint32) || u32::try_from(*n).is_ok();
        // Rust would also take a plus, which cannot be here.
        match number.parse::<u64>().ok().filter(is_in_range) {
            Some(number) => *self = Self::Plain(number.into()),
            None => place.wrong(&format!("number {number}"), &kind.name()),
        }
    }
}
