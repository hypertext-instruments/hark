//! The signatures of the built-in functions. Their behavior is in the engine.

use hark_har::schema::ObjectKind;

use crate::types::Type;

/// A built-in function.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(missing_docs, reason = "each is described in the specification")]
pub enum Function {
    Url,
    Json,
    Jwt,
    DateTime,
    UrlDecode,
    Base64Decode,
    Lower,
    JsonPath,
    Extract,
    InDomain,
    InCidr,
    Len,
    Count,
    Entropy,
    Md5,
    Sha1,
    Sha256,
    Abs,
    Sum,
    Min,
    Max,
    Mean,
    StdDev,
    Distinct,
    Deltas,
}

/// What a function accepts in one position.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Param {
    /// A string, URL or body.
    String,

    /// A number.
    Number,

    /// Any list, or a named list.
    List,

    /// A list of numbers.
    Numbers,

    /// A list of numbers, or a list of times.
    Ordered,

    /// A string, or a list of strings.
    Strings,

    /// A regular expression literal.
    Regex,
}

/// The type of a function's result.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Returns {
    /// True or false.
    Bool,

    /// A number.
    Number,

    /// A list of numbers.
    Numbers,

    /// A string.
    String,

    /// A URL.
    Url,

    /// A time.
    Time,

    /// A decoded JSON Web Token.
    Jwt,

    /// Known only at run time.
    Dynamic,

    /// A list of values known only at run time.
    Dynamics,

    /// The type of the items of the first argument.
    Item,

    /// The type of the first argument.
    Same,
}

/// A function's name and types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Signature {
    /// The name rules use.
    pub name: &'static str,

    /// The function.
    pub function: Function,

    /// What it accepts.
    pub params: &'static [Param],

    /// What it returns.
    pub returns: Returns,
}

const fn signature(
    name: &'static str,
    function: Function,
    params: &'static [Param],
    returns: Returns,
) -> Signature {
    Signature {
        name,
        function,
        params,
        returns,
    }
}

const ONE_STRING: &[Param] = &[Param::String];

/// Every built-in function.
pub const FUNCTIONS: &[Signature] = &[
    signature("url", Function::Url, ONE_STRING, Returns::Url),
    signature("json", Function::Json, ONE_STRING, Returns::Dynamic),
    signature("jwt", Function::Jwt, ONE_STRING, Returns::Jwt),
    signature("datetime", Function::DateTime, ONE_STRING, Returns::Time),
    signature(
        "urldecode",
        Function::UrlDecode,
        ONE_STRING,
        Returns::String,
    ),
    signature(
        "base64decode",
        Function::Base64Decode,
        ONE_STRING,
        Returns::String,
    ),
    signature("lower", Function::Lower, ONE_STRING, Returns::String),
    signature(
        "jsonpath",
        Function::JsonPath,
        &[Param::String, Param::String],
        Returns::Dynamics,
    ),
    signature(
        "extract",
        Function::Extract,
        &[Param::String, Param::Regex, Param::Number],
        Returns::String,
    ),
    signature(
        "in_domain",
        Function::InDomain,
        &[Param::String, Param::Strings],
        Returns::Bool,
    ),
    signature(
        "in_cidr",
        Function::InCidr,
        &[Param::String, Param::Strings],
        Returns::Bool,
    ),
    signature("len", Function::Len, ONE_STRING, Returns::Number),
    signature("count", Function::Count, &[Param::List], Returns::Number),
    signature("entropy", Function::Entropy, ONE_STRING, Returns::Number),
    signature("md5", Function::Md5, ONE_STRING, Returns::String),
    signature("sha1", Function::Sha1, ONE_STRING, Returns::String),
    signature("sha256", Function::Sha256, ONE_STRING, Returns::String),
    signature("abs", Function::Abs, &[Param::Number], Returns::Number),
    signature("sum", Function::Sum, &[Param::Numbers], Returns::Number),
    signature("min", Function::Min, &[Param::Ordered], Returns::Item),
    signature("max", Function::Max, &[Param::Ordered], Returns::Item),
    signature("mean", Function::Mean, &[Param::Numbers], Returns::Number),
    signature(
        "stddev",
        Function::StdDev,
        &[Param::Numbers],
        Returns::Number,
    ),
    signature(
        "distinct",
        Function::Distinct,
        &[Param::List],
        Returns::Same,
    ),
    signature(
        "deltas",
        Function::Deltas,
        &[Param::Ordered],
        Returns::Numbers,
    ),
];

/// Finds a function by name.
#[must_use]
pub fn function(name: &str) -> Option<&'static Signature> {
    FUNCTIONS.iter().find(|signature| signature.name == name)
}

impl Param {
    /// Whether an argument of type `ty` is acceptable.
    #[must_use]
    pub fn accepts(self, ty: &Type) -> bool {
        match (self, ty) {
            (Self::Regex, _) => false,
            (_, Type::Dynamic) | (Self::List, Type::List(_) | Type::Named(_)) => true,
            (Self::Strings, Type::List(item)) => item.can_be_string(),
            (Self::String | Self::Strings, ty) => ty.is_string(),
            (Self::Number, ty) => *ty == Type::Number,
            (Self::Numbers, Type::List(item)) => item.can_be(&Type::Number),
            (Self::Ordered, Type::List(item)) => {
                item.can_be(&Type::Number) || item.can_be(&Type::Time)
            }
            _ => false,
        }
    }

    /// What to call the parameter in a message.
    #[must_use]
    pub const fn describe(self) -> &'static str {
        match self {
            Self::String => "a string",
            Self::Number => "a number",
            Self::List => "a list",
            Self::Numbers => "a list of numbers",
            Self::Ordered => "a list of numbers or times",
            Self::Strings => "a string or a list of strings",
            Self::Regex => "a regular expression",
        }
    }
}

impl Returns {
    /// The result type, given the type of the first argument.
    #[must_use]
    pub fn resolve(self, first: Option<&Type>) -> Type {
        match self {
            Self::Bool => Type::Bool,
            Self::Number => Type::Number,
            Self::Numbers => Type::list(Type::Number),
            Self::String => Type::String,
            Self::Url => Type::Url,
            Self::Time => Type::Time,
            Self::Jwt => Type::Object(ObjectKind::Jwt),
            Self::Dynamic => Type::Dynamic,
            Self::Dynamics => Type::list(Type::Dynamic),
            Self::Item => match first {
                Some(Type::List(item)) => (**item).clone(),
                _ => Type::Dynamic,
            },
            Self::Same => match first {
                Some(Type::Named(kind)) => Type::list(Type::Object(kind.item())),
                Some(ty) => ty.clone(),
                None => Type::Dynamic,
            },
        }
    }
}
