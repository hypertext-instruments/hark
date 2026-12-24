//! JSON values that are cheap to clone, and a parser that tolerates what HAR writers emit.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use indexmap::IndexMap;
use serde::de::{Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};

use crate::Text;

/// The deepest nesting that [`parse`] accepts, whatever limit it is given. Values are
/// walked recursively, so this keeps them within a normal thread's stack.
pub const MAX_NESTING: usize = 512;

/// The members of a JSON object, in file order.
pub type JsonMap = IndexMap<Arc<str>, Json>;

/// A JSON value.
#[derive(Debug, Clone)]
pub enum Json {
    /// `null`
    Null,

    /// `true` or `false`
    Bool(bool),

    /// A number that is a 64-bit integer.
    Int(i64),

    /// Any other number.
    Float(f64),

    /// A string.
    Str(Text),

    /// An array.
    Array(Arc<Vec<Self>>),

    /// An object.
    Object(Arc<JsonMap>),
}

impl Json {
    /// The members, if this is an object.
    #[must_use]
    pub const fn as_object(&self) -> Option<&Arc<JsonMap>> {
        match self {
            Self::Object(map) => Some(map),
            _ => None,
        }
    }

    /// The items, if this is an array.
    #[must_use]
    pub const fn as_array(&self) -> Option<&Arc<Vec<Self>>> {
        match self {
            Self::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The bytes, if this is a string.
    #[must_use]
    pub const fn as_str(&self) -> Option<&Text> {
        match self {
            Self::Str(text) => Some(text),
            _ => None,
        }
    }

    /// The value as a double, if this is a number.
    #[must_use]
    pub const fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(*value as f64),
            Self::Float(value) => Some(*value),
            _ => None,
        }
    }
}

impl From<&str> for Json {
    fn from(text: &str) -> Self {
        Self::Str(text.as_bytes().into())
    }
}

/// Numbers compare by value, and objects without regard to order.
impl PartialEq for Json {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Null, Self::Null) => true,
            (Self::Bool(a), Self::Bool(b)) => a == b,
            (Self::Int(a), Self::Int(b)) => a == b,
            (Self::Str(a), Self::Str(b)) => a == b,
            (Self::Array(a), Self::Array(b)) => a == b,
            (Self::Object(a), Self::Object(b)) => a == b,
            _ => match (self.as_f64(), other.as_f64()) {
                (Some(a), Some(b)) => a == b,
                _ => false,
            },
        }
    }
}

/// Why text is not usable as JSON.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum JsonError {
    /// The text is not valid JSON.
    #[error("{0}")]
    Invalid(String),

    /// The text nests more deeply than allowed.
    #[error("the JSON nests more than {0} levels deep")]
    TooDeep(usize),
}

/// Parses JSON, ignoring a byte-order mark.
///
/// Escaped surrogates without a partner, which JavaScript writes and strict parsers
/// reject, become U+FFFD.
///
/// # Errors
///
/// Returns [`JsonError::TooDeep`] when the text nests more than `max_nesting` levels, or
/// more than [`MAX_NESTING`], and [`JsonError::Invalid`] when it is not JSON.
pub fn parse(bytes: &[u8], max_nesting: usize) -> Result<Json, JsonError> {
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let max_nesting = max_nesting.min(MAX_NESTING);
    if nesting_exceeds(bytes, max_nesting) {
        return Err(JsonError::TooDeep(max_nesting));
    }
    let bytes = replace_lone_surrogates(bytes);
    let mut deserializer = serde_json::Deserializer::from_slice(&bytes);
    // Nesting was checked above, against the caller's limit rather than a fixed one.
    deserializer.disable_recursion_limit();
    let value = Json::deserialize(&mut deserializer);
    value
        .and_then(|value| deserializer.end().map(|()| value))
        .map_err(|error| JsonError::Invalid(error.to_string()))
}

fn nesting_exceeds(bytes: &[u8], limit: usize) -> bool {
    let mut depth = 0_usize;
    let mut in_string = false;
    let mut at = 0;
    while at < bytes.len() {
        match bytes[at] {
            b'\\' if in_string => at += 1,
            b'"' => in_string = !in_string,
            b'[' | b'{' if !in_string => {
                depth += 1;
                if depth > limit {
                    return true;
                }
            }
            b']' | b'}' if !in_string => depth = depth.saturating_sub(1),
            _ => {}
        }
        at += 1;
    }
    false
}

/// Overwrites `\uD800`-style escapes that are not half of a pair with `\uFFFD`.
fn replace_lone_surrogates(bytes: &[u8]) -> Cow<'_, [u8]> {
    let unit = |at: usize| -> Option<u16> {
        let digits = bytes.get(at..at + 6)?.strip_prefix(b"\\u")?;
        u16::from_str_radix(std::str::from_utf8(digits).ok()?, 16).ok()
    };
    let mut lone = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'\\' {
            at += 1;
            continue;
        }
        at += match unit(at) {
            Some(0xD800..=0xDBFF) if matches!(unit(at + 6), Some(0xDC00..=0xDFFF)) => 12,
            Some(0xD800..=0xDFFF) => {
                lone.push(at);
                6
            }
            Some(_) => 6,
            None => 2,
        };
    }
    if lone.is_empty() {
        return Cow::Borrowed(bytes);
    }
    let mut fixed = bytes.to_vec();
    for at in lone {
        fixed[at..at + 6].copy_from_slice(b"\\uFFFD");
    }
    Cow::Owned(fixed)
}

impl<'de> Deserialize<'de> for Json {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(JsonVisitor)
    }
}

struct JsonVisitor;

impl<'de> Visitor<'de> for JsonVisitor {
    type Value = Json;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E>(self) -> Result<Json, E> {
        Ok(Json::Null)
    }

    fn visit_bool<E>(self, value: bool) -> Result<Json, E> {
        Ok(Json::Bool(value))
    }

    fn visit_i64<E>(self, value: i64) -> Result<Json, E> {
        Ok(Json::Int(value))
    }

    fn visit_u64<E>(self, value: u64) -> Result<Json, E> {
        Ok(i64::try_from(value).map_or(Json::Float(value as f64), Json::Int))
    }

    fn visit_f64<E>(self, value: f64) -> Result<Json, E> {
        Ok(Json::Float(value))
    }

    fn visit_str<E>(self, value: &str) -> Result<Json, E> {
        Ok(Json::from(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Json, A::Error> {
        let mut items = Vec::new();
        while let Some(item) = seq.next_element()? {
            items.push(item);
        }
        Ok(Json::Array(Arc::new(items)))
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Json, A::Error> {
        let mut members = JsonMap::new();
        while let Some((key, value)) = map.next_entry::<String, Json>()? {
            members.insert(key.into(), value);
        }
        Ok(Json::Object(Arc::new(members)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_member_order_and_number_kinds() {
        let json = parse(
            b"\xef\xbb\xbf{\"b\": 1, \"a\": [1.5, 18446744073709551615]}",
            8,
        )
        .unwrap();
        let map = json.as_object().unwrap();
        assert_eq!(
            map.keys().map(AsRef::as_ref).collect::<Vec<_>>(),
            ["b", "a"]
        );
        assert!(matches!(map["b"], Json::Int(1)));
        assert!(matches!(map["a"].as_array().unwrap()[1], Json::Float(_)));
    }

    #[test]
    fn repairs_lone_surrogates_only() {
        let json = parse(br#""\ud83d\ude00 \ud83d \\ud83d \udc00""#, 8).unwrap();
        assert_eq!(json, Json::from("\u{1f600} \u{fffd} \\ud83d \u{fffd}"));
    }

    #[test]
    fn nesting_is_limited() {
        assert!(parse(b"[[\"[[[[\\\"[[\"]]", 2).is_ok());
        assert_eq!(parse(b"[[[]]]", 2), Err(JsonError::TooDeep(2)));
        let deep = "[".repeat(1_000_000);
        assert_eq!(
            parse(deep.as_bytes(), usize::MAX),
            Err(JsonError::TooDeep(MAX_NESTING))
        );
        let deepest = format!("{}{}", "[".repeat(MAX_NESTING), "]".repeat(MAX_NESTING));
        assert!(parse(deepest.as_bytes(), usize::MAX).is_ok());
    }

    #[test]
    fn rejects_what_is_not_json() {
        for bad in ["", "{", "[1,]", "1 2", "nul", "\"\\u12\""] {
            assert!(
                matches!(parse(bad.as_bytes(), 8), Err(JsonError::Invalid(_))),
                "{bad}"
            );
        }
        assert!(parse(b"\"\xff\"", 8).is_err());
    }

    #[test]
    fn equality_ignores_order_and_number_kind() {
        let a = parse(br#"{"a": 1, "b": 2.0}"#, 8).unwrap();
        let b = parse(br#"{"b": 2, "a": 1.0}"#, 8).unwrap();
        assert_eq!(a, b);
    }
}
