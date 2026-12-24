//! Answers an editor's questions about a place in a rule file: what could stand there, and
//! what does.
//!
//! The rules are checked as always, and on the way the checker notes down what it knows at
//! the cursor. So the answer always agrees with what the rules mean.

use std::collections::HashMap;
use std::io;
use std::ops::Range;

use hark_har::schema::{self, BODY_PARTS, ObjectKind, TIME_PARTS, URL_PARTS};
use hark_syntax::cursor::word_at;
use hark_syntax::span::{FileId, Span};
use hark_syntax::words;

use crate::builtins::Signature;
use crate::resolve::Compiler;
use crate::types::{ExtensionFunction, Type};

/// The longest definition that is shown, in characters.
const MAX_DEFINITION: usize = 200;

/// Takes the place of the word that is being written.
const PLACEHOLDER: &str = "x_";

/// A place in a rule file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor<'a> {
    /// The file, which is the one that is compiled or one that it includes.
    pub file: &'a str,

    /// The offset in it, in bytes.
    pub offset: usize,
}

/// The kinds of thing that a name can stand for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ItemKind {
    /// A field, or a part of a value such as `.host`.
    Field,

    /// A function of a value, such as `.has()`.
    Method,

    /// A function.
    Function,

    /// A variable of a loop, comprehension or `with`.
    Variable,

    /// A set of entries from `select`.
    Set,

    /// A constant.
    Constant,

    /// A value that the host supplies.
    External,

    /// A rule.
    Rule,

    /// An extension.
    Extension,

    /// A pattern.
    Pattern,

    /// A reserved word.
    Keyword,
}

/// A name that a rule can use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// The name, as a rule writes it.
    pub name: String,

    /// What it stands for.
    pub kind: ItemKind,

    /// Its type or definition, as code.
    pub detail: String,

    /// What it is, in Markdown. It may be empty.
    pub doc: String,
}

impl Item {
    pub(crate) fn new(
        name: impl Into<String>,
        kind: ItemKind,
        detail: impl Into<String>,
        doc: impl Into<String>,
    ) -> Self {
        Self {
            name: name.into(),
            kind,
            detail: detail.into(),
            doc: doc.into(),
        }
    }

    /// A name for a value.
    pub(crate) fn value(name: &str, kind: ItemKind, ty: &Type, doc: &str) -> Self {
        Self::new(name, kind, format!("{name}: {}", ty.name()), doc)
    }

    pub(crate) fn function(signature: &Signature) -> Self {
        Self::new(
            signature.name,
            ItemKind::Function,
            signature.usage,
            signature.doc,
        )
    }

    pub(crate) fn extension_function(function: &ExtensionFunction) -> Self {
        let params: Vec<_> = function.params.iter().map(Type::name).collect();
        let (name, params) = (&function.name, params.join(", "));
        let detail = format!("{name}({params}) -> {}", function.returns.name());
        Self::new(name, ItemKind::Function, detail, "")
    }

    fn keyword(word: &str) -> Self {
        let doc = words::describe(word).unwrap_or_default();
        Self::new(word, ItemKind::Keyword, word, doc)
    }
}

/// What could stand at a cursor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Completions {
    /// The word to replace. It is empty if the cursor is not at one.
    pub range: Range<usize>,

    /// The names to choose from, with those defined closest to the cursor first.
    pub items: Vec<Item>,
}

/// What the word at a cursor is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Description {
    /// The word.
    pub range: Range<usize>,

    /// What it stands for.
    pub item: Item,
}

/// A question to answer while checking.
#[derive(Debug)]
pub(crate) struct Probe {
    pub(crate) file: String,
    offset: usize,

    /// Whether to ask what could stand there, rather than what does.
    completes: bool,

    /// The file with the cursor, once it has been read.
    source: Option<Source>,

    /// Every name that could stand at the cursor, once the checker got there.
    items: Option<Vec<Item>>,

    /// The reserved words that could.
    pub(crate) words: Vec<&'static str>,

    /// How the names of the files were defined.
    pub(crate) definitions: HashMap<String, Item>,
}

#[derive(Debug)]
struct Source {
    id: FileId,

    /// The text that is checked, with the placeholder.
    text: String,

    /// The word at the cursor in the original text.
    word: Range<usize>,
}

impl Probe {
    /// The text to check in place of a file's own, and where the word of interest starts in
    /// it, if this is the file with the cursor.
    pub(crate) fn enter(&mut self, id: FileId, path: &str, text: &str) -> Option<(String, usize)> {
        if self.source.is_some() || self.file != path {
            return None;
        }
        let word = word_at(text, self.offset)?;
        let mut text = text.to_owned();
        if self.completes {
            let is_sigil = |c: char| !c.is_ascii_alphanumeric() && c != '_';
            let sigil = usize::from(text[word.clone()].starts_with(is_sigil));
            text.replace_range(word.start + sigil..word.end, PLACEHOLDER);
        }
        let start = word.start;
        self.source = Some(Source {
            id,
            text: text.clone(),
            word,
        });
        Some((text, start))
    }

    /// Whether the question is about the name at `span`, and still open.
    pub(crate) fn is_about(&self, span: Span) -> bool {
        self.items.is_none()
            && self
                .source
                .as_ref()
                .is_some_and(|source| source.id == span.file && source.word.start == span.start)
    }

    /// Whether a `(` directly follows the name at `span`, which MUST be in the file with the
    /// cursor.
    pub(crate) fn is_called(&self, span: Span) -> bool {
        let source = self.source.as_ref();
        source.is_some_and(|source| source.text[span.end..].starts_with('('))
    }

    pub(crate) fn answer(&mut self, items: Vec<Item>) {
        self.items = Some(items);
    }

    /// The text at `span`, which MUST be in the file with the cursor.
    pub(crate) fn definition(&self, span: Span) -> String {
        let source = self.source.as_ref();
        one_line(
            source
                .and_then(|source| source.text.get(span.start..span.end))
                .unwrap_or_default(),
        )
    }
}

/// A definition as one line that is not too long.
pub(crate) fn one_line(text: &str) -> String {
    let lines: Vec<_> = text.lines().map(str::trim).collect();
    let line = lines.join(" ");
    match line.char_indices().nth(MAX_DEFINITION) {
        Some((end, _)) => format!("{}…", &line[..end]),
        None => line,
    }
}

impl Compiler {
    /// What could stand at a cursor, in rules that need not be finished or correct. `name`,
    /// `text` and `load` are as in [`Self::compile_with`].
    ///
    /// Returns `None` where there is nothing to suggest.
    #[must_use]
    pub fn complete_with(
        &self,
        name: &str,
        text: &str,
        cursor: Cursor<'_>,
        load: impl Fn(&str) -> io::Result<String>,
    ) -> Option<Completions> {
        let probe = self.probe(name, text, new_probe(cursor, true), &load);
        let source = probe.source?;
        let mut items = probe.items.unwrap_or_default();
        items.extend(probe.words.iter().map(|word| Item::keyword(word)));
        (!items.is_empty()).then_some(Completions {
            range: source.word,
            items,
        })
    }

    /// What the word at a cursor is. `name`, `text` and `load` are as in
    /// [`Self::compile_with`].
    ///
    /// Returns `None` if it is not known.
    #[must_use]
    pub fn describe_with(
        &self,
        name: &str,
        text: &str,
        cursor: Cursor<'_>,
        load: impl Fn(&str) -> io::Result<String>,
    ) -> Option<Description> {
        let probe = self.probe(name, text, new_probe(cursor, false), &load);
        let source = probe.source?;
        let word = &source.text[source.word.clone()];
        let known = probe.items.into_iter().flatten().find(|item| {
            // `#a` is about the pattern `$a`.
            item.name == word
                || (item.kind == ItemKind::Pattern && item.name.get(1..) == word.get(1..))
        });
        let keyword = || {
            let is_keyword = probe.words.contains(&word) && words::describe(word).is_some();
            is_keyword.then(|| Item::keyword(word))
        };
        Some(Description {
            item: known.or_else(keyword)?,
            range: source.word,
        })
    }
}

fn new_probe(cursor: Cursor<'_>, completes: bool) -> Probe {
    Probe {
        file: cursor.file.to_owned(),
        offset: cursor.offset,
        completes,
        source: None,
        items: None,
        words: Vec::new(),
        definitions: HashMap::new(),
    }
}

/// What can follow a value of type `ty` and a dot.
pub(crate) fn members(ty: &Type) -> Vec<Item> {
    fn parts<P>(parts: &[schema::Part<P>]) -> Vec<Item> {
        let item =
            |part: &schema::Part<P>| Item::value(part.0, ItemKind::Field, &part.2.into(), part.3);
        parts.iter().map(item).collect()
    }
    match ty {
        Type::Url => parts(URL_PARTS),
        Type::Time => parts(TIME_PARTS),
        Type::Body => parts(BODY_PARTS),
        Type::Object(kind) => fields(*kind),
        Type::Named(_) => vec![
            Item::new(
                "has",
                ItemKind::Method,
                "has(name) -> bool",
                "Whether any item has that name.",
            ),
            Item::new(
                "all",
                ItemKind::Method,
                "all(name) -> list",
                "Every value with that name. `[\"name\"]` gives only the first.",
            ),
        ],
        _ => Vec::new(),
    }
}

/// The fields of an object, and those that Chrome adds to it.
pub(crate) fn fields(kind: ObjectKind) -> Vec<Item> {
    let known = schema::fields(kind)
        .iter()
        .map(|field| Item::value(field.name, ItemKind::Field, &field.ty.into(), field.doc));
    let vendor = schema::VENDOR_FIELDS
        .iter()
        .filter(|(object, ..)| *object == kind)
        .map(|(_, name, doc)| Item::value(name, ItemKind::Field, &Type::Dynamic, doc));
    known.chain(vendor).collect()
}
