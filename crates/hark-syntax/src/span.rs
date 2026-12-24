//! Positions in source text, and the files they point into.

use std::fmt;

/// Identifies a file in a [`SourceMap`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct FileId(pub u32);

/// A byte range in one source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Span {
    /// The file the range is in.
    pub file: FileId,

    /// Offset of the first byte.
    pub start: usize,

    /// Offset just past the last byte.
    pub end: usize,
}

impl Span {
    /// Creates a span covering `start..end` in `file`.
    #[must_use]
    pub const fn new(file: FileId, start: usize, end: usize) -> Self {
        Self { file, start, end }
    }

    /// The smallest span covering both `self` and `other`, which MUST be in the same file.
    #[must_use]
    pub fn to(self, other: Self) -> Self {
        Self {
            file: self.file,
            start: self.start.min(other.start),
            end: self.end.max(other.end),
        }
    }
}

/// A line and column for people, both counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Location<'a> {
    /// The name the file was added under.
    pub file: &'a str,

    /// Line number.
    pub line: usize,

    /// Column number, in characters.
    pub column: usize,
}

impl fmt::Display for Location<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}:{}", self.file, self.line, self.column)
    }
}

#[derive(Debug, Clone)]
struct SourceFile {
    name: String,
    text: String,
}

/// The source files of one compilation.
#[derive(Debug, Clone, Default)]
pub struct SourceMap {
    files: Vec<SourceFile>,
}

impl SourceMap {
    /// Creates an empty map.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a file and returns its ID.
    pub fn add(&mut self, name: impl Into<String>, text: impl Into<String>) -> FileId {
        let id = FileId(u32::try_from(self.files.len()).unwrap_or(u32::MAX));
        self.files.push(SourceFile {
            name: name.into(),
            text: text.into(),
        });
        id
    }

    /// The text of a file, or an empty string for an ID from another map.
    #[must_use]
    pub fn text(&self, id: FileId) -> &str {
        self.file(id).map_or("", |file| file.text.as_str())
    }

    /// The line and column where `span` starts.
    #[must_use]
    pub fn locate(&self, span: Span) -> Location<'_> {
        let (name, text) = self
            .file(span.file)
            .map_or(("", ""), |file| (file.name.as_str(), file.text.as_str()));
        let before = text.get(..span.start).unwrap_or(text);
        let line_start = before.rfind('\n').map_or(0, |at| at + 1);
        Location {
            file: name,
            line: before.matches('\n').count() + 1,
            column: before[line_start..].chars().count() + 1,
        }
    }

    /// The whole line on which `span` starts, without its line ending.
    #[must_use]
    pub fn line(&self, span: Span) -> &str {
        let text = self.text(span.file);
        let start = span.start.min(text.len());
        let from = text[..start].rfind('\n').map_or(0, |at| at + 1);
        let to = text[start..].find('\n').map_or(text.len(), |at| start + at);
        text[from..to].trim_end_matches('\r')
    }

    fn file(&self, id: FileId) -> Option<&SourceFile> {
        self.files.get(usize::try_from(id.0).ok()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locates_by_character_not_byte() {
        let mut map = SourceMap::new();
        let file = map.add("a.hark", "one\n\"é\" two\n");
        let span = Span::new(file, 9, 12);
        assert_eq!(map.locate(span).to_string(), "a.hark:2:5");
        assert_eq!(map.line(span), "\"é\" two");
    }
}
