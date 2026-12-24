//! Divides values into buffers, and finds patterns in them.

use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use hark_compiler::program::{Pattern, Shape};
use hark_har::body::base64_decode;
use hark_har::json::{Json, JsonMap};
use hark_har::schema::NamedKind;
use hark_har::{Entry, Text};

use crate::limits::{Limit, Limits};
use crate::value::Value;

/// Something to search, and what to call it.
#[derive(Debug)]
pub(crate) struct Buffer {
    pub(crate) entry: usize,
    pub(crate) name: BufferName,
    pub(crate) bytes: Text,
}

/// The path of a buffer, such as `request.headers[3]`.
#[derive(Debug, Clone)]
pub(crate) struct BufferName {
    path: Path,
    index: Option<usize>,
    field: &'static str,
}

#[derive(Debug, Clone)]
enum Path {
    Fixed(&'static str),
    Written(Arc<str>),
}

impl fmt::Display for BufferName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match &self.path {
            Path::Fixed(path) => path,
            Path::Written(path) => path,
        })?;
        if let Some(index) = self.index {
            write!(f, "[{index}]")?;
        }
        f.write_str(self.field)
    }
}

/// One match of a pattern.
#[derive(Debug, Clone)]
pub(crate) struct Hit {
    pub(crate) buffer: Rc<Buffer>,
    pub(crate) start: usize,
    pub(crate) len: usize,
}

impl Hit {
    pub(crate) fn bytes(&self) -> &[u8] {
        &self.buffer.bytes[self.start..self.start + self.len]
    }
}

/// Finds a pattern in some buffers.
pub(crate) fn find(
    pattern: &Pattern,
    buffers: &[Rc<Buffer>],
    limits: &Limits,
) -> Result<Vec<Hit>, Limit> {
    let mut hits = Vec::new();
    for buffer in buffers {
        let mut from = 0;
        while let Some(found) = pattern.matcher.find_at(&buffer.bytes, from) {
            if hits.len() == limits.matches {
                return Err(Limit::Matches);
            }
            from = found.end;
            hits.push(Hit {
                buffer: Rc::clone(buffer),
                start: found.start,
                len: found.len(),
            });
        }
    }
    Ok(hits)
}

/// Collects the buffers of one entry.
pub(crate) struct Buffers<'a> {
    entry: usize,
    limits: &'a Limits,
    out: Vec<Rc<Buffer>>,
}

impl<'a> Buffers<'a> {
    /// Divides `value` into buffers. `path` is what to call it.
    pub(crate) fn of(
        entries: &[Entry],
        entry: usize,
        value: &Value,
        shape: &Shape,
        path: &Arc<str>,
        limits: &'a Limits,
    ) -> Result<Vec<Rc<Buffer>>, Limit> {
        let mut buffers = Self {
            entry,
            limits,
            out: Vec::new(),
        };
        let path = Path::Written(Arc::clone(path));
        match shape {
            Shape::String => {
                if let Some(text) = value.as_text() {
                    buffers.push(path, None, "", Arc::clone(text));
                }
            }
            Shape::Strings => {
                for (index, item) in value.list_items().unwrap_or_default().iter().enumerate() {
                    if let Some(text) = item.as_text() {
                        buffers.push(path.clone(), Some(index), "", Arc::clone(text));
                    }
                }
            }
            Shape::Items(kind) => {
                if let Value::Named(_, items) = value {
                    buffers.items(*kind, items, &path);
                }
            }
            Shape::Values(kind, name) => {
                if let Value::Named(_, items) = value {
                    buffers.values(*kind, name, items, &path);
                }
            }
            Shape::Messages => {
                if let Value::Json(Json::Array(items)) = value {
                    buffers.messages(items, &path);
                }
            }
            Shape::Entry | Shape::Request | Shape::Response => {
                let Value::Object(object) = value else {
                    return Ok(buffers.out);
                };
                buffers.entry = object.owner;
                if let Some(entry) = entries.get(object.owner) {
                    buffers.whole(entry, shape)?;
                }
            }
        }
        Ok(buffers.out)
    }

    fn push(&mut self, path: Path, index: Option<usize>, field: &'static str, bytes: Text) {
        self.out.push(Rc::new(Buffer {
            entry: self.entry,
            name: BufferName { path, index, field },
            bytes,
        }));
    }

    /// A string member of an object.
    fn member(&mut self, map: &JsonMap, name: &str, path: &'static str) {
        if let Some(text) = map.get(name).and_then(Json::as_str) {
            self.push(Path::Fixed(path), None, "", Arc::clone(text));
        }
    }

    fn headers(&mut self, map: &JsonMap, path: &'static str) {
        if let Some(headers) = map.get("headers").and_then(Json::as_array) {
            self.items(NamedKind::Headers, headers, &Path::Fixed(path));
        }
    }

    fn body(&mut self, body: Option<&Text>, path: &'static str) -> Result<(), Limit> {
        if let Some(body) = body {
            if body.len() > self.limits.body_bytes {
                return Err(Limit::BodyBytes);
            }
            self.push(Path::Fixed(path), None, "", Arc::clone(body));
        }
        Ok(())
    }

    /// The parts of an entry, or of its request or response alone.
    fn whole(&mut self, entry: &Entry, shape: &Shape) -> Result<(), Limit> {
        let object = |name: &str| entry.json.get(name).and_then(Json::as_object);
        if matches!(shape, Shape::Entry | Shape::Request) {
            if let Some(request) = object("request") {
                self.member(request, "url", "request.url");
                self.headers(request, "request.headers");
            }
            self.body(entry.request_body.as_ref(), "request.body")?;
        }
        if matches!(shape, Shape::Entry | Shape::Response) {
            if let Some(response) = object("response") {
                self.member(response, "statusText", "response.statusText");
                self.headers(response, "response.headers");
            }
            self.body(entry.response_body.as_ref(), "response.body")?;
        }
        if matches!(shape, Shape::Entry) {
            let messages = entry.json.get("_webSocketMessages");
            if let Some(messages) = messages.and_then(Json::as_array) {
                self.messages(messages, &Path::Fixed("_webSocketMessages"));
            }
        }
        Ok(())
    }

    fn items(&mut self, kind: NamedKind, items: &[Json], path: &Path) {
        let separator: &[u8] = if kind == NamedKind::Headers {
            b": "
        } else {
            b"="
        };
        for (index, item) in items.iter().enumerate() {
            let Some(item) = item.as_object() else {
                continue;
            };
            let part = |name| item.get(name).and_then(Json::as_str).map_or(&[][..], |t| t);
            let bytes = [part("name"), separator, part("value")].concat();
            self.push(path.clone(), Some(index), "", bytes.into());
        }
    }

    fn values(&mut self, kind: NamedKind, name: &[u8], items: &[Json], path: &Path) {
        for (index, item) in items.iter().enumerate() {
            if !is_named(kind, item, name) {
                continue;
            }
            let value = item
                .as_object()
                .and_then(|item| item.get("value")?.as_str());
            if let Some(value) = value {
                self.push(path.clone(), Some(index), ".value", Arc::clone(value));
            }
        }
    }

    fn messages(&mut self, messages: &[Json], path: &Path) {
        for (index, message) in messages.iter().enumerate() {
            let Some(message) = message.as_object() else {
                continue;
            };
            let Some(data) = message.get("data").and_then(Json::as_str) else {
                continue;
            };
            let is_binary = message.get("opcode").and_then(Json::as_f64) == Some(2.0);
            let decoded = is_binary.then(|| base64_decode(data)).flatten();
            let bytes = decoded.map_or_else(|| Arc::clone(data), Text::from);
            self.push(path.clone(), Some(index), ".data", bytes);
        }
    }
}

/// Whether an item of a named list has the given name.
pub(crate) fn is_named(kind: NamedKind, item: &Json, name: &[u8]) -> bool {
    item.as_object()
        .and_then(|item| item.get("name")?.as_str())
        .is_some_and(|found| kind.same_name(found, name))
}
