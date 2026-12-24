//! A loaded HAR file.

use std::sync::Arc;

use crate::json::{Json, JsonMap};
use crate::time::Time;
use crate::url::Url;
use crate::{Text, body};

/// A loaded HAR file.
///
/// Stored fields are read from the JSON on demand. What is kept here besides is what takes
/// more than one field to work out.
#[derive(Debug, Clone)]
pub struct Har {
    pub(crate) log: Arc<JsonMap>,
    pub(crate) entries: Vec<Entry>,
    pub(crate) pages: Vec<Page>,
    pub(crate) warnings: Vec<Warning>,
}

impl Har {
    /// The `log` object.
    #[must_use]
    pub const fn log(&self) -> &Arc<JsonMap> {
        &self.log
    }

    /// The entries, in file order.
    #[must_use]
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The pages, in file order.
    #[must_use]
    pub fn pages(&self) -> &[Page] {
        &self.pages
    }

    /// Problems that did not stop the file from loading.
    #[must_use]
    pub fn warnings(&self) -> &[Warning] {
        &self.warnings
    }
}

/// An item of `log.entries`.
#[derive(Debug, Clone)]
pub struct Entry {
    /// The entry as stored.
    pub json: Arc<JsonMap>,

    /// The index of the entry's page.
    pub page: Option<usize>,

    /// When the entry started.
    pub started: Option<Time>,

    /// Whether the entry went to another site than its page's document.
    pub third_party: Option<bool>,

    /// The request body.
    pub request_body: Option<Text>,

    /// The decoded response body.
    pub response_body: Option<Text>,
}

/// An item of `log.pages`.
#[derive(Debug, Clone)]
pub struct Page {
    /// The page as stored.
    pub json: Arc<JsonMap>,

    /// The indexes of the page's entries.
    pub entries: Vec<usize>,

    /// The index of the entry that loaded the page's HTML.
    pub document: Option<usize>,
}

/// A problem with part of a HAR file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Warning {
    /// The entry it is about.
    pub entry: usize,

    /// What the problem is.
    pub message: &'static str,
}

impl std::fmt::Display for Warning {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "entry {}: {}", self.entry, self.message)
    }
}

/// A string member, or nothing.
pub(crate) fn member<'a>(map: &'a JsonMap, name: &str) -> &'a [u8] {
    map.get(name)
        .and_then(Json::as_str)
        .map_or(&[], |text| text)
}

fn object<'a>(map: &'a JsonMap, name: &str) -> Option<&'a Arc<JsonMap>> {
    map.get(name)?.as_object()
}

impl Entry {
    pub(crate) fn new(json: Arc<JsonMap>) -> (Self, Option<&'static str>) {
        let post_data = object(&json, "request").and_then(|request| object(request, "postData"));
        let content = object(&json, "response").and_then(|response| object(response, "content"));
        let request_body = post_data.and_then(|data| body::request_body(data));
        let (response_body, warning) =
            match content.map_or(Ok(None), |content| body::response_body(content)) {
                Ok(body) => (body, None),
                Err(message) => (None, Some(message)),
            };
        let entry = Self {
            started: Time::parse(member(&json, "startedDateTime")),
            page: None,
            third_party: None,
            request_body,
            response_body,
            json,
        };
        (entry, warning)
    }

    pub(crate) fn site(&self) -> Option<Vec<u8>> {
        let request = object(&self.json, "request")?;
        Url::parse(member(request, "url")).site()
    }

    /// Whether the entry could be a page's document: HTML, and not a redirect.
    pub(crate) fn is_document(&self) -> bool {
        let Some(response) = object(&self.json, "response") else {
            return false;
        };
        let mime = object(response, "content")
            .map(|content| body::mime_essence(member(content, "mimeType")))
            .unwrap_or_default();
        let redirects = matches!(
            response.get("status"),
            Some(Json::Int(301 | 302 | 303 | 307 | 308))
        );
        matches!(mime.as_slice(), b"text/html" | b"application/xhtml+xml") && !redirects
    }
}
