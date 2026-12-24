//! The types of expressions.

use std::fmt;

use hark_har::schema::{FieldType, NamedKind, ObjectKind};

/// The type of an expression.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    /// True or false.
    Bool,

    /// An integer or a double.
    Number,

    /// A sequence of bytes.
    String,

    /// A string with URL parts.
    Url,

    /// A point in time.
    Time,

    /// A string with `.json` and `.form`.
    Body,

    /// A list of name and value items.
    Named(NamedKind),

    /// A list.
    List(Box<Self>),

    /// An object with a fixed set of fields.
    Object(ObjectKind),

    /// Known only at run time.
    Dynamic,
}

impl Type {
    /// A list of `item`.
    #[must_use]
    pub fn list(item: Self) -> Self {
        Self::List(Box::new(item))
    }

    /// A list of entries.
    #[must_use]
    pub fn entries() -> Self {
        Self::list(Self::Object(ObjectKind::Entry))
    }

    /// A short name, as the specification writes it.
    #[must_use]
    pub fn name(&self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Number => "number",
            Self::String => "string",
            Self::Url => "url",
            Self::Time => "time",
            Self::Body => "body",
            Self::Named(_) => "named list",
            Self::List(item) if **item == Self::Object(ObjectKind::Entry) => "list of entries",
            Self::List(item) if **item == Self::Object(ObjectKind::Page) => "list of pages",
            Self::List(_) => "list",
            Self::Object(kind) => kind.name(),
            Self::Dynamic => "dynamic",
        }
    }

    /// Whether a value of this type is always a string.
    #[must_use]
    pub const fn is_string(&self) -> bool {
        matches!(self, Self::String | Self::Url | Self::Body)
    }

    /// Whether a value of this type can be used as a string.
    #[must_use]
    pub const fn can_be_string(&self) -> bool {
        self.is_string() || matches!(self, Self::Dynamic)
    }

    /// Whether a value of this type can be used as `other`.
    #[must_use]
    pub fn can_be(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Dynamic, _) | (_, Self::Dynamic) => true,
            (Self::List(a), Self::List(b)) => a.can_be(b),
            (a, b) => a == b || (a.is_string() && b.is_string()),
        }
    }

    /// The narrowest type that covers both.
    #[must_use]
    pub fn union(self, other: &Self) -> Self {
        if self == *other {
            self
        } else if self.is_string() && other.is_string() {
            Self::String
        } else {
            Self::Dynamic
        }
    }
}

impl From<FieldType> for Type {
    fn from(ty: FieldType) -> Self {
        match ty {
            FieldType::Bool => Self::Bool,
            FieldType::Number => Self::Number,
            FieldType::String => Self::String,
            FieldType::Strings => Self::list(Self::String),
            FieldType::Url => Self::Url,
            FieldType::Time => Self::Time,
            FieldType::Body => Self::Body,
            FieldType::Named(kind) => Self::Named(kind),
            FieldType::Entries => Self::entries(),
            FieldType::Pages => Self::list(Self::Object(ObjectKind::Page)),
            FieldType::Object(kind) => Self::Object(kind),
            FieldType::Dynamic => Self::Dynamic,
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool => f.write_str("a boolean"),
            Self::Number => f.write_str("a number"),
            Self::String => f.write_str("a string"),
            Self::Url => f.write_str("a URL"),
            Self::Time => f.write_str("a time"),
            Self::Body => f.write_str("a body"),
            Self::Named(NamedKind::Headers) => f.write_str("a list of headers"),
            Self::Named(NamedKind::Cookies) => f.write_str("a list of cookies"),
            Self::Named(NamedKind::Query) => f.write_str("a query string"),
            Self::Named(NamedKind::Params) => f.write_str("a list of form parameters"),
            Self::List(item) if **item == Self::Object(ObjectKind::Entry) => {
                f.write_str("a list of entries")
            }
            Self::List(_) => f.write_str("a list"),
            Self::Object(kind) => write!(f, "the {} object", kind.name()),
            Self::Dynamic => f.write_str("a dynamic value"),
        }
    }
}

/// The functions a host adds under one name, for rules that `import` it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Extension {
    /// The name that rules import.
    pub name: String,

    /// The functions, called as `name.function()`.
    pub functions: Vec<ExtensionFunction>,
}

/// The signature of a host function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExtensionFunction {
    /// The function's name.
    pub name: String,

    /// The types of its arguments.
    pub params: Vec<Type>,

    /// The type of its result.
    pub returns: Type,
}
