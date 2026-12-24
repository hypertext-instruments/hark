//! What a scan found.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hark_compiler::program::{MetaValue, Scope};
use serde::ser::{Serialize, SerializeMap, Serializer};
use sha2::{Digest, Sha256};

use crate::functions::hex;
use crate::limits::Limit;

/// What a scan found.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    /// The matches: `entry` rules entry by entry, then `page` rules page by page, then
    /// `log` rules.
    pub matches: Vec<Match>,

    /// The rules that could not be decided.
    pub errors: Vec<RuleError>,
}

/// One rule that matched one entry, one page, or the log.
///
/// It serializes to the JSON object that the specification describes.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Match {
    /// The rule's name.
    pub rule: String,

    /// The rule's scope.
    #[serde(serialize_with = "display")]
    pub scope: Scope,

    /// The rule's tags.
    pub tags: Vec<String>,

    /// The rule's `meta` section.
    pub meta: Meta,

    /// The entry that matched, or the entries that made a page or log rule true.
    pub entries: Vec<usize>,

    /// The page's `id`, for a page rule. It is missing if the page has none.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub page: Option<String>,

    /// Where the rule's patterns matched.
    pub matches: Vec<PatternMatch>,
}

/// One place where a pattern matched.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct PatternMatch {
    /// The pattern's name, with its `$`.
    pub pattern: String,

    /// The entry.
    pub entry: usize,

    /// The path of the buffer.
    pub target: String,

    /// The offset of the match in the buffer, in bytes.
    pub offset: usize,

    /// The length of the match, in bytes.
    pub length: usize,

    /// The matched bytes, or a hash of them.
    pub text: String,

    /// How `text` is encoded, if it is not as is.
    #[serde(rename = "textEncoding", skip_serializing_if = "Option::is_none")]
    pub text_encoding: Option<&'static str>,
}

/// A rule's `meta` section, in source order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Meta(pub Vec<(String, MetaValue)>);

/// A rule that reached a limit, so that whether it matches is unknown.
///
/// If the rule is `global`, no other rule of its scope was evaluated on the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleError {
    /// The rule's name.
    pub rule: String,

    /// The rule's scope.
    pub scope: Scope,

    /// The index of the entry or page. For a `log` rule it is 0.
    pub item: usize,

    /// The limit.
    pub limit: Limit,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rule `{}` on ", self.rule)?;
        match self.scope {
            Scope::Log => f.write_str("the log")?,
            scope => write!(f, "{scope} {}", self.item)?,
        }
        write!(f, ": {}", self.limit)
    }
}

fn display<T: fmt::Display, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_str(value)
}

impl Serialize for Meta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (name, value) in &self.0 {
            match value {
                MetaValue::String(value) => map.serialize_entry(name, value)?,
                MetaValue::Int(value) => map.serialize_entry(name, value)?,
                MetaValue::Float(value) => map.serialize_entry(name, value)?,
                MetaValue::Bool(value) => map.serialize_entry(name, value)?,
            }
        }
        map.end()
    }
}

/// The `text` and `textEncoding` of a match.
pub(crate) fn matched_text(bytes: &[u8], redact: bool) -> (String, Option<&'static str>) {
    if redact {
        let digest = hex(&Sha256::digest(bytes)[..8]);
        return (format!("sha256:{digest}"), None);
    }
    std::str::from_utf8(bytes).map_or_else(
        |_| (STANDARD.encode(bytes), Some("base64")),
        |text| (text.to_owned(), None),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_plain_encoded_or_hashed() {
        assert_eq!(matched_text(b"abc", false), ("abc".to_owned(), None));
        assert_eq!(
            matched_text(b"\xff\x00", false),
            ("/wA=".to_owned(), Some("base64"))
        );
        assert_eq!(
            matched_text(b"abc", true),
            ("sha256:ba7816bf8f01cfea".to_owned(), None)
        );
    }
}
