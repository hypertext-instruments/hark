//! Reads a HAR file into a [`Har`].

use std::collections::HashMap;
use std::sync::Arc;

use crate::json::{self, Json, JsonMap};
use crate::model::{Entry, Har, Page, Warning, member};
use crate::{Error, Text};

/// Settings for loading a HAR file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadOptions {
    /// The deepest that the file's JSON may nest. Values above
    /// [`json::MAX_NESTING`](crate::json::MAX_NESTING) have no further effect.
    pub max_nesting: usize,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self { max_nesting: 128 }
    }
}

impl Har {
    /// Loads a HAR file.
    ///
    /// Everything but `log.entries` is optional. An entry that is not an object keeps its
    /// number and has no fields.
    ///
    /// # Errors
    ///
    /// Returns an error if the bytes are not UTF-8 JSON, nest too deeply, or have no
    /// `log.entries` array.
    pub fn from_slice(bytes: &[u8], options: LoadOptions) -> Result<Self, Error> {
        let root = json::parse(bytes, options.max_nesting)?;
        let log = root
            .as_object()
            .and_then(|root| root.get("log")?.as_object())
            .ok_or(Error::NoEntries)?;
        let items = log
            .get("entries")
            .and_then(Json::as_array)
            .ok_or(Error::NoEntries)?;

        let mut warnings = Vec::new();
        let mut entries = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let (entry, warning) = Entry::new(object_or_empty(item));
            entries.push(entry);
            warnings.extend(warning.map(|message| Warning {
                entry: index,
                message,
            }));
        }
        let mut pages: Vec<Page> = log
            .get("pages")
            .and_then(Json::as_array)
            .map(|pages| pages.iter().map(new_page).collect())
            .unwrap_or_default();
        link(&mut entries, &mut pages);
        Ok(Self {
            log: Arc::clone(log),
            entries,
            pages,
            warnings,
        })
    }
}

fn object_or_empty(json: &Json) -> Arc<JsonMap> {
    json.as_object().cloned().unwrap_or_default()
}

fn new_page(json: &Json) -> Page {
    Page {
        json: object_or_empty(json),
        entries: Vec::new(),
        document: None,
    }
}

/// Works out which entries are on which page, and which of them are third-party.
fn link(entries: &mut [Entry], pages: &mut [Page]) {
    let mut by_id: HashMap<Text, usize> = HashMap::new();
    for (index, page) in pages.iter().enumerate() {
        if let Some(id) = page.json.get("id").and_then(Json::as_str) {
            by_id.entry(Arc::clone(id)).or_insert(index);
        }
    }
    for (index, entry) in entries.iter_mut().enumerate() {
        if entry.json.contains_key("pageref") {
            entry.page = by_id.get(member(&entry.json, "pageref")).copied();
        }
        if let Some(page) = entry.page {
            pages[page].entries.push(index);
        }
    }
    for page in pages {
        page.document = page
            .entries
            .iter()
            .copied()
            .filter(|&index| entries[index].is_document())
            // An entry without a start time sorts last.
            .min_by_key(|&index| (entries[index].started.is_none(), entries[index].started));
        let Some(site) = page.document.and_then(|index| entries[index].site()) else {
            continue;
        };
        for &index in &page.entries {
            entries[index].third_party = entries[index].site().map(|other| other != site);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn load(text: &str) -> Result<Har, Error> {
        Har::from_slice(text.as_bytes(), LoadOptions::default())
    }

    fn entry(url: &str, status: u16, mime: &str, started: &str) -> String {
        format!(
            r#"{{"pageref": "p", "startedDateTime": "{started}", "request": {{"url": "{url}"}},
                "response": {{"status": {status}, "content": {{"mimeType": "{mime}"}}}}}}"#
        )
    }

    #[test]
    fn only_entries_are_required() {
        for bad in ["{}", "[]", r#"{"log": {}}"#, r#"{"log": {"entries": {}}}"#] {
            assert_eq!(load(bad).unwrap_err(), Error::NoEntries, "{bad}");
        }
        assert!(matches!(load("nope").unwrap_err(), Error::Json(_)));
        let har = load(r#"{"log": {"entries": [null, 7, {}]}}"#).unwrap();
        assert_eq!(har.entries().len(), 3);
    }

    #[test]
    fn the_document_is_the_earliest_html_that_is_not_a_redirect() {
        let html = "text/html; charset=utf-8";
        let entries = [
            entry(
                "https://ads.example.net/x",
                200,
                html,
                "2026-01-01T00:00:03Z",
            ),
            entry(
                "https://old.example.org/",
                302,
                html,
                "2026-01-01T00:00:00Z",
            ),
            entry(
                "https://www.shop.example/",
                200,
                html,
                "2026-01-01T00:00:01Z",
            ),
            entry("https://cdn.shop.example/a.js", 200, "text/javascript", ""),
            "{\"pageref\": \"gone\"}".to_owned(),
        ];
        let har = load(&format!(
            r#"{{"log": {{"pages": [{{"id": "p"}}, {{"id": "p"}}], "entries": [{}]}}}}"#,
            entries.join(",")
        ))
        .unwrap();
        assert_eq!(har.pages()[0].document, Some(2));
        assert_eq!(har.pages()[0].entries, [0, 1, 2, 3]);
        assert!(har.pages()[1].entries.is_empty());
        let third_party: Vec<_> = har
            .entries()
            .iter()
            .map(|entry| entry.third_party)
            .collect();
        assert_eq!(
            third_party,
            [Some(true), Some(true), Some(false), Some(false), None]
        );
    }

    #[test]
    fn a_bad_body_is_a_warning() {
        let har = load(
            r#"{"log": {"entries": [{}, {"response": {"content":
                {"text": "%", "encoding": "base64"}}}]}}"#,
        )
        .unwrap();
        assert_eq!(har.warnings()[0].entry, 1);
        assert!(har.entries()[1].response_body.is_none());
    }
}
