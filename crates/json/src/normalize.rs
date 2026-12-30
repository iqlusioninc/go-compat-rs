//! Normalization for JSON decoded through a Go interface.

use alloc::{
    collections::{BTreeMap, BTreeSet, btree_map},
    string::String,
    vec::Vec,
};
use core::slice;

use crate::{
    decode::{Kind, Value, parse},
    float64, json_string,
};

const OUT_OF_RANGE: &str = "number outside float64 range";

#[derive(Clone, Copy)]
enum Order {
    Sorted,
    LastOccurrence,
}

fn check_discarded(value: &Value) -> Result<(), String> {
    // A field overwritten by another occurrence must still decode.
    let valid = value.all(|node| match &node.kind {
        Kind::Number(text) => text.parse().is_ok_and(f64::is_finite),
        _ => true,
    });
    if valid {
        Ok(())
    } else {
        Err(OUT_OF_RANGE.into())
    }
}

enum Frame<'a> {
    Array(slice::Iter<'a, Value>),
    Object(btree_map::IntoIter<&'a str, &'a Value>),
    Ordered(Vec<(&'a str, &'a Value)>),
}

impl<'a> Frame<'a> {
    fn object(fields: &'a [(String, Value)], order: Order) -> Result<Self, String> {
        match order {
            Order::Sorted => {
                let mut sorted = BTreeMap::new();
                for (key, value) in fields {
                    if let Some(old) = sorted.insert(key.as_str(), value) {
                        check_discarded(old)?;
                    }
                }
                Ok(Self::Object(sorted.into_iter()))
            }
            Order::LastOccurrence => {
                // Go orderedmap moves repeated keys to the end. Collect
                // backwards and pop to retain the last occurrence order.
                let mut seen = BTreeSet::new();
                let mut reverse = Vec::new();
                for (key, value) in fields.iter().rev() {
                    if seen.insert(key.as_str()) {
                        reverse.push((key.as_str(), value));
                    } else {
                        check_discarded(value)?;
                    }
                }
                Ok(Self::Ordered(reverse))
            }
        }
    }

    fn next(&mut self, out: &mut String, first: bool) -> Option<&'a Value> {
        let (key, value) = match self {
            Self::Array(items) => (None, items.next()?),
            Self::Ordered(fields) => {
                let (key, value) = fields.pop()?;
                (Some(key), value)
            }
            Self::Object(fields) => {
                let (key, value) = fields.next()?;
                (Some(key), value)
            }
        };
        if !first {
            out.push(',');
        }
        if let Some(key) = key {
            json_string(out, key);
            out.push(':');
        }
        Some(value)
    }

    fn delimiters(&self) -> (char, char) {
        match self {
            Self::Array(_) => ('[', ']'),
            Self::Object(_) | Self::Ordered(_) => ('{', '}'),
        }
    }
}

/// Decode into a generic Go JSON value and marshal it again.
/// Sort object keys, keep the last value for each
/// decoded key, and pass numbers through `float64`. Array order is stable.
///
/// Typed integer fields and messages passed verbatim to a contract
/// require their original encoding.
///
/// # Errors
/// Returns a syntax error or an error if any number overflows `float64`.
pub fn normalize(input: &[u8]) -> Result<String, String> {
    marshal_sorted(&parse(input)?)
}

/// Marshal a decoded generic Go JSON value with sorted object keys.
/// Use this after editing fields in a [parsed value](crate::decode::parse).
/// Number literals take the same float64 path as [`normalize`]. Source
/// spans are ignored.
///
/// # Errors
/// Returns an error for a number outside the finite binary64 range,
/// including one in an overwritten member that is still in the tree.
pub fn marshal_sorted(value: &Value) -> Result<String, String> {
    marshal(value, Order::Sorted)
}

/// Encode an already decoded JSON value in Go ordered map order.
/// The last occurrence of a decoded key determines its position and
/// value. This applies to objects nested in arrays too.
///
/// # Errors
/// Returns an error for a number outside the finite binary64 range.
pub fn marshal_ordered(value: &Value) -> Result<String, String> {
    marshal(value, Order::LastOccurrence)
}

fn marshal(mut current: &Value, order: Order) -> Result<String, String> {
    let mut out = String::new();
    let mut stack = Vec::new();
    loop {
        let container = match &current.kind {
            Kind::Array(items) => Some(Frame::Array(items.iter())),
            Kind::Object(fields) => Some(Frame::object(fields, order)?),
            Kind::Number(text) => {
                let number = text.parse().ok().and_then(float64).ok_or(OUT_OF_RANGE)?;
                out.push_str(&number);
                None
            }
            Kind::Null => {
                out.push_str("null");
                None
            }
            Kind::Bool(b) => {
                out.push_str(if *b { "true" } else { "false" });
                None
            }
            Kind::String(s) => {
                json_string(&mut out, s);
                None
            }
        };

        if let Some(mut frame) = container {
            let (open, close) = frame.delimiters();
            out.push(open);
            if let Some(child) = frame.next(&mut out, true) {
                stack.push(frame);
                current = child;
                continue;
            }
            out.push(close);
        }

        // This value is complete. Close any finished parents and then
        // resume at the first ancestor that has another child.
        loop {
            let Some(parent) = stack.last_mut() else {
                return Ok(out);
            };
            if let Some(child) = parent.next(&mut out, false) {
                current = child;
                break;
            }
            out.push(parent.delimiters().1);
            stack.pop();
        }
    }
}
