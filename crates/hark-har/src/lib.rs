//! HAR files as HARK rules see them.
//!
//! [`Har`] loads a file and works out what the format leaves implicit: decoded bodies,
//! which page an entry is on, and whether it is third-party. [`schema`] lists every field
//! a rule can name and its type; the type checker and the evaluator both read it, so they
//! cannot disagree.
//!
//! This crate knows nothing about rules.

pub mod body;
pub mod json;
pub mod jsonpath;
mod load;
mod model;
pub mod schema;
pub mod time;
pub mod url;

use std::sync::Arc;

pub use json::{Json, JsonMap};
pub use load::LoadOptions;
pub use model::{Entry, Har, Page, Warning};

/// A string as HARK sees one: bytes that are normally, but not always, UTF-8. Cloning is
/// cheap.
pub type Text = Arc<[u8]>;

/// Why a HAR file cannot be scanned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The file is not valid JSON.
    #[error("not a HAR file: {0}")]
    Json(json::JsonError),

    /// The file is JSON, but not a HAR.
    #[error("not a HAR file: `log.entries` is missing or not an array")]
    NoEntries,
}

// Not a `#[from]`, which would also make it the source. The message has it already, and
// whoever prints the whole chain would show it twice.
impl From<json::JsonError> for Error {
    fn from(error: json::JsonError) -> Self {
        Self::Json(error)
    }
}
