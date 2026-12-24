//! Runtime values.

use std::cmp::Ordering;
use std::sync::Arc;

use hark_har::json::{Json, JsonMap};
use hark_har::schema::{NamedKind, ObjectKind};
use hark_har::time::{Ms, Time};
use hark_har::{Text, body};

/// A value during evaluation. Cloning is cheap.
#[derive(Debug, Clone)]
pub enum Value {
    /// Missing data.
    Undefined,

    /// True or false.
    Bool(bool),

    /// An integer.
    Int(i64),

    /// A double. Never infinite or NaN.
    Float(f64),

    /// A string.
    String(Text),

    /// A URL.
    Url(Text),

    /// A point in time.
    Time(Time),

    /// The body of a request or response.
    Body(Body),

    /// A list.
    List(Arc<Vec<Self>>),

    /// A list of name and value items.
    Named(NamedKind, Arc<Vec<Json>>),

    /// A JSON array or object. Other JSON values become one of the kinds above.
    Json(Json),

    /// An object with a fixed set of fields.
    Object(Object),
}

/// The body of a request or response.
#[derive(Debug, Clone)]
pub struct Body {
    /// The decoded body.
    pub text: Text,

    /// The entry it belongs to.
    pub entry: usize,

    /// Whether it is the response's body, rather than the request's.
    pub is_response: bool,
}

/// An object with a fixed set of fields.
#[derive(Debug, Clone)]
pub struct Object {
    /// What the object is.
    pub kind: ObjectKind,

    /// The index of the page, or of the entry that the object is or belongs to.
    pub owner: usize,

    /// The stored fields.
    pub map: Arc<JsonMap>,
}

impl Value {
    /// The value of some JSON. `null` is [`Value::Undefined`].
    #[must_use]
    pub fn from_json(json: &Json) -> Self {
        match json {
            Json::Null => Self::Undefined,
            Json::Bool(value) => Self::Bool(*value),
            Json::Int(value) => Self::Int(*value),
            Json::Float(value) => Self::from(*value),
            Json::Str(text) => Self::String(Arc::clone(text)),
            Json::Array(_) | Json::Object(_) => Self::Json(json.clone()),
        }
    }

    /// A list of values.
    #[must_use]
    pub fn list(items: Vec<Self>) -> Self {
        Self::List(Arc::new(items))
    }

    /// Whether this is [`Value::Undefined`].
    #[must_use]
    pub const fn is_undefined(&self) -> bool {
        matches!(self, Self::Undefined)
    }

    /// The value as a boolean. Nothing but a boolean is ever one.
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The bytes of a string, URL or body.
    #[must_use]
    pub const fn as_text(&self) -> Option<&Text> {
        match self {
            Self::String(text) | Self::Url(text) => Some(text),
            Self::Body(body) => Some(&body.text),
            _ => None,
        }
    }

    /// The value as a double, if it is a number.
    #[must_use]
    pub const fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Int(value) => Some(*value as f64),
            Self::Float(value) => Some(*value),
            _ => None,
        }
    }

    /// The value as an integer, if it is a whole number.
    #[must_use]
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Self::Int(value) => Some(*value),
            Self::Float(value) if value.fract() == 0.0 && value.abs() < 9e18 => Some(*value as i64),
            _ => None,
        }
    }

    /// The index of the entry, if this is one.
    #[must_use]
    pub fn as_entry(&self) -> Option<usize> {
        match self {
            Self::Object(object) if object.kind == ObjectKind::Entry => Some(object.owner),
            _ => None,
        }
    }

    /// The number of items, if this is a list of any kind.
    #[must_use]
    pub fn list_len(&self) -> Option<usize> {
        match self {
            Self::List(items) => Some(items.len()),
            Self::Named(_, items) | Self::Json(Json::Array(items)) => Some(items.len()),
            _ => None,
        }
    }

    /// An item of a list of any kind.
    #[must_use]
    pub fn list_item(&self, index: usize) -> Option<Self> {
        match self {
            Self::List(items) => items.get(index).cloned(),
            Self::Json(Json::Array(items)) => items.get(index).map(Self::from_json),
            Self::Named(kind, items) => items.get(index).map(|item| {
                Self::Object(Object {
                    kind: kind.item(),
                    owner: 0,
                    map: item.as_object().cloned().unwrap_or_default(),
                })
            }),
            _ => None,
        }
    }

    /// The items of a list of any kind.
    pub(crate) fn list_items(&self) -> Option<Vec<Self>> {
        (0..self.list_len()?).map(|at| self.list_item(at)).collect()
    }

    /// Whether two values are equal, or `None` if they cannot be compared.
    pub(crate) fn equals(&self, other: &Self) -> Option<bool> {
        if let (Some(a), Some(b)) = (self.as_text(), other.as_text()) {
            return Some(a == b);
        }
        match (self, other) {
            (Self::Bool(a), Self::Bool(b)) => Some(a == b),
            (Self::Int(a), Self::Int(b)) => Some(a == b),
            (Self::Time(a), Self::Time(b)) => Some(a == b),
            (Self::Json(a @ Json::Object(_)), Self::Json(b @ Json::Object(_)))
            | (Self::Json(a @ Json::Array(_)), Self::Json(b @ Json::Array(_))) => Some(a == b),
            (Self::Object(a), Self::Object(b)) if a.kind == b.kind => Some(match a.kind {
                ObjectKind::Entry | ObjectKind::Page => a.owner == b.owner,
                _ => a.map == b.map,
            }),
            _ => {
                if let (Some(a), Some(b)) = (self.as_f64(), other.as_f64()) {
                    return Some(a == b);
                }
                let (a, b) = (self.list_items()?, other.list_items()?);
                if a.len() != b.len() {
                    return Some(false);
                }
                let mut all = Some(true);
                for (a, b) in a.iter().zip(&b) {
                    match a.equals(b) {
                        Some(true) => {}
                        Some(false) => return Some(false),
                        None => all = None,
                    }
                }
                all
            }
        }
    }

    /// How two values are ordered, or `None` if they cannot be.
    pub(crate) fn order(&self, other: &Self) -> Option<Ordering> {
        if let (Some(a), Some(b)) = (self.as_text(), other.as_text()) {
            return Some(a.cmp(b));
        }
        match (self, other) {
            (Self::Int(a), Self::Int(b)) => Some(a.cmp(b)),
            (Self::Time(a), Self::Time(b)) => Some(a.cmp(b)),
            _ => self.as_f64()?.partial_cmp(&other.as_f64()?),
        }
    }

    /// Bytes that are the same for two values exactly when the values are equal.
    pub(crate) fn key(&self, out: &mut Vec<u8>) {
        let mut tagged = |tag: u8, bytes: &[u8]| {
            out.push(tag);
            out.extend_from_slice(&bytes.len().to_le_bytes());
            out.extend_from_slice(bytes);
        };
        if let Some(text) = self.as_text() {
            return tagged(b's', text);
        }
        if let Some(value) = self.as_i64() {
            return tagged(b'i', &value.to_le_bytes());
        }
        match self {
            Self::Bool(value) => tagged(b'b', &[u8::from(*value)]),
            Self::Float(value) => tagged(b'f', &value.to_bits().to_le_bytes()),
            Self::Time(time) => tagged(b't', &time.epoch_ms().as_f64().to_bits().to_le_bytes()),
            Self::Object(object) if matches!(object.kind, ObjectKind::Entry | ObjectKind::Page) => {
                tagged(b'o', &object.owner.to_le_bytes());
            }
            Self::Object(object) => map_key(&object.map, out),
            Self::Json(Json::Object(map)) => map_key(map, out),
            _ => {
                let items = self.list_items().unwrap_or_default();
                tagged(b'l', &items.len().to_le_bytes());
                for item in items {
                    item.key(out);
                }
            }
        }
    }
}

fn map_key(map: &JsonMap, out: &mut Vec<u8>) {
    let mut members: Vec<_> = map.iter().collect();
    members.sort_unstable_by_key(|(name, _)| *name);
    out.push(b'm');
    out.extend_from_slice(&members.len().to_le_bytes());
    for (name, value) in members {
        Value::String(name.as_bytes().into()).key(out);
        Value::from_json(value).key(out);
    }
}

impl From<bool> for Value {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

impl From<i64> for Value {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<usize> for Value {
    fn from(value: usize) -> Self {
        i64::try_from(value).map_or(Self::Undefined, Self::Int)
    }
}

/// Infinity and NaN become [`Value::Undefined`].
impl From<f64> for Value {
    fn from(value: f64) -> Self {
        if value.is_finite() {
            Self::Float(value)
        } else {
            Self::Undefined
        }
    }
}

impl From<Vec<u8>> for Value {
    fn from(bytes: Vec<u8>) -> Self {
        Self::String(bytes.into())
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Self::String(text.as_bytes().into())
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Self::from(text.into_bytes())
    }
}

impl From<Ms> for Value {
    fn from(ms: Ms) -> Self {
        ms.whole()
            .map_or_else(|| Self::from(ms.as_f64()), Self::Int)
    }
}

/// `None` becomes [`Value::Undefined`].
impl<T: Into<Self>> From<Option<T>> for Value {
    fn from(value: Option<T>) -> Self {
        value.map_or(Self::Undefined, Into::into)
    }
}

impl Body {
    /// The body as a form, from `params` if the request stored them.
    pub(crate) fn form(&self, params: Option<&Arc<Vec<Json>>>) -> Value {
        let items = params.map_or_else(|| Arc::new(body::parse_form(&self.text)), Arc::clone);
        Value::Named(NamedKind::Params, items)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hark_har::json::parse;

    fn json(text: &str) -> Value {
        Value::from_json(&parse(text.as_bytes(), 16).unwrap())
    }

    #[test]
    fn only_comparable_values_compare() {
        assert_eq!(Value::Int(1).equals(&Value::Float(1.0)), Some(true));
        assert_eq!(Value::Int(1).equals(&Value::from("1")), None);
        assert_eq!(Value::Undefined.equals(&Value::Undefined), None);
        let list = Value::list(vec![Value::from("a"), Value::Int(2)]);
        assert_eq!(json(r#"["a", 2]"#).equals(&list), Some(true));
        assert_eq!(json(r#"["a", 3]"#).equals(&list), Some(false));
        assert_eq!(json(r#"["a", null]"#).equals(&list), None);
        assert_eq!(
            Value::from("b").order(&Value::from("a")),
            Some(Ordering::Greater)
        );
        assert_eq!(Value::Bool(true).order(&Value::Bool(false)), None);
    }

    #[test]
    fn keys_agree_with_equality() {
        let key = |value: &Value| {
            let mut out = Vec::new();
            value.key(&mut out);
            out
        };
        assert_eq!(key(&Value::Int(1)), key(&Value::Float(1.0)));
        assert_eq!(
            key(&json(r#"{"a": 1, "b": 2}"#)),
            key(&json(r#"{"b": 2, "a": 1}"#))
        );
        assert_ne!(key(&json(r#"["ab"]"#)), key(&json(r#"["a", "b"]"#)));
        assert_ne!(key(&Value::from("1")), key(&Value::Int(1)));
    }

    #[test]
    fn numbers_are_always_finite() {
        assert!(Value::from(f64::NAN).is_undefined());
        assert!(Value::from(1.0 / 0.0).is_undefined());
    }
}
