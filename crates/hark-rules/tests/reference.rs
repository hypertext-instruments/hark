//! Keeps the tables of the book's reference in step with the code.
//!
//! A table stands between two comments: `<!-- table: request -->`, with the object it is about, or
//! `<!-- functions: len entropy -->`, and `<!-- end -->`. After a change to a field or a function,
//! write the tables again with:
//!
//! ```bash
//! UPDATE_BOOK=1 cargo test -p hark-rules --test reference
//! ```
//!
//! The conditions below each table are written by hand, and MUST use everything in it.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::{env, fs};

use hark_compiler::Type;
use hark_compiler::builtins::{self, FUNCTIONS, Returns};
use hark_har::schema::{
    self, BODY_PARTS, Derived, FieldType, ObjectKind, Source, TIME_PARTS, URL_PARTS, VENDOR_FIELDS,
};

const PAGES: [&str; 2] = ["fields.md", "functions.md"];

/// The objects with a table: what the page calls it, the kind, and what goes before a field.
const OBJECTS: &[(&str, ObjectKind, &str)] = &[
    ("entry", ObjectKind::Entry, ""),
    ("request", ObjectKind::Request, "request."),
    (
        "request.postData",
        ObjectKind::PostData,
        "request.postData.",
    ),
    ("response", ObjectKind::Response, "response."),
    ("response.content", ObjectKind::Content, "response.content."),
    ("header", ObjectKind::Header, "."),
    ("cookie", ObjectKind::Cookie, "."),
    ("parameter", ObjectKind::Param, "."),
    ("timings", ObjectKind::Timings, "timings."),
    ("cache", ObjectKind::Cache, "cache."),
    (
        "cache.beforeRequest",
        ObjectKind::CacheState,
        "cache.beforeRequest.",
    ),
    ("page", ObjectKind::Page, "page."),
    (
        "page.pageTimings",
        ObjectKind::PageTimings,
        "page.pageTimings.",
    ),
    ("log", ObjectKind::Log, "log."),
    ("log.creator", ObjectKind::Tool, "log.creator."),
    ("jwt", ObjectKind::Jwt, "."),
];

/// One line of a table: the name, how to write it, its type, and what it is.
struct Row {
    name: &'static str,

    usage: String,

    ty: &'static str,

    doc: String,
}

fn page(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../book/src/reference")
        .join(name)
}

fn type_name(ty: FieldType) -> &'static str {
    match ty {
        FieldType::Object(ObjectKind::Entry) => "entry",
        FieldType::Object(ObjectKind::Page) => "page",
        FieldType::Object(_) => "object",
        ty => Type::from(ty).name(),
    }
}

const fn result_name(returns: Returns) -> &'static str {
    match returns {
        Returns::Bool => "bool",
        Returns::Number => "number",
        Returns::String => "string",
        Returns::Url => "url",
        Returns::Time => "time",
        Returns::Jwt => "object",
        Returns::Dynamic => "dynamic",
        Returns::Item => "number or time",
        Returns::Numbers | Returns::Dynamics | Returns::Same => "list",
    }
}

fn parts<P>(parts: &[schema::Part<P>]) -> Vec<Row> {
    let row = |(name, _, ty, doc): &schema::Part<P>| Row {
        name,
        usage: format!(".{name}"),
        ty: type_name(*ty),
        doc: (*doc).to_owned(),
    };
    parts.iter().map(row).collect()
}

fn vendor_fields() -> Vec<Row> {
    let row = |(kind, name, doc): &(ObjectKind, &'static str, &str)| {
        let prefix = OBJECTS.iter().find(|object| object.1 == *kind).unwrap().2;
        Row {
            name,
            usage: format!("{prefix}{name}"),
            ty: "dynamic",
            doc: (*doc).to_owned(),
        }
    };
    VENDOR_FIELDS.iter().map(row).collect()
}

fn fields(kind: ObjectKind, prefix: &str) -> Vec<Row> {
    // The page says once that everything can have a comment.
    let fields = schema::fields(kind).iter();
    let fields = fields.filter(|field| field.name != "comment");
    let row = |field: &schema::Field| Row {
        name: field.name,
        usage: format!("{prefix}{}", field.name),
        ty: type_name(field.ty),
        doc: match field.source {
            // These two are in the file under the same name.
            Source::Derived(Derived::LogEntries | Derived::LogPages) => field.doc.to_owned(),
            Source::Derived(_) => format!("{} Computed by HARK.", field.doc),
            _ => field.doc.to_owned(),
        },
    };
    fields.map(row).collect()
}

fn functions(names: &str) -> Vec<Row> {
    let row = |name| {
        let function = builtins::function(name).unwrap_or_else(|| panic!("no function {name}"));
        Row {
            name: function.name,
            usage: function.usage.to_owned(),
            ty: result_name(function.returns),
            doc: function.doc.to_owned(),
        }
    };
    names.split(' ').map(row).collect()
}

/// The titles of the columns, and the rows, for the text of a comment.
fn rows(marker: &str) -> (&'static str, Vec<Row>) {
    if let Some(names) = marker.strip_prefix("functions: ") {
        return ("Function | Gives | Result", functions(names));
    }
    let rows = match marker.strip_prefix("table: ").unwrap() {
        "url" => parts(URL_PARTS),
        "time" => parts(TIME_PARTS),
        "body" => parts(BODY_PARTS),
        "vendor" => vendor_fields(),
        name => {
            let object = OBJECTS.iter().find(|object| object.0 == name);
            let (_, kind, prefix) = object.unwrap_or_else(|| panic!("no object {name}"));
            fields(*kind, prefix)
        }
    };
    ("Field | Type | What it is", rows)
}

fn table(titles: &str, rows: &[Row]) -> String {
    let mut table = format!("| {titles} |\n| --- | --- | --- |\n");
    for Row { usage, ty, doc, .. } in rows {
        assert!(!doc.contains('|'), "{usage}");
        table.push_str(&format!("| `{usage}` | {ty} | {doc} |\n"));
    }
    table
}

/// The tables of a page: the text of the comment, the table, and what follows until the next one.
fn tables(text: &str) -> Vec<(&str, &str, &str)> {
    let mut tables = Vec::new();
    let markers = text
        .split("<!-- ")
        .filter(|part| part.starts_with("table: ") || part.starts_with("functions: "));
    for part in markers {
        let (marker, table) = part.split_once(" -->\n").unwrap();
        tables.push((marker, table, ""));
    }
    let after = text.split("<!-- end -->\n").skip(1);
    assert_eq!(tables.len(), after.clone().count());
    for (table, after) in tables.iter_mut().zip(after) {
        table.2 = after.split("<!-- ").next().unwrap();
    }
    tables
}

/// The conditions in the text below a table.
fn conditions(text: &str) -> String {
    let blocks = text.split("```hark,conditions\n").skip(1);
    blocks
        .map(|rest| rest.split("```").next().unwrap())
        .collect()
}

#[test]
fn tables_are_up_to_date() {
    for name in PAGES {
        let path = page(name);
        let old = fs::read_to_string(&path).unwrap();
        let mut new = old.clone();
        for (marker, shown, _) in tables(&old) {
            let (titles, rows) = rows(marker);
            let start = format!("<!-- {marker} -->\n");
            new = new.replace(
                &format!("{start}{shown}<!-- end -->\n"),
                &format!("{start}{}<!-- end -->\n", table(titles, &rows)),
            );
        }
        if env::var_os("UPDATE_BOOK").is_some() {
            fs::write(&path, new).unwrap();
        } else {
            let help = "run `UPDATE_BOOK=1 cargo test -p hark-rules --test reference`";
            assert!(old == new, "{name} is out of date: {help}");
        }
    }
}

#[test]
fn everything_is_listed_once_and_used() {
    let mut markers = BTreeSet::new();
    let mut listed = BTreeSet::new();
    for name in PAGES {
        let text = fs::read_to_string(page(name)).unwrap();
        for (marker, _, after) in tables(&text) {
            assert!(markers.insert(marker.to_owned()), "{marker} is there twice");
            let conditions = conditions(after);
            let is_word = |c: char| c.is_alphanumeric() || c == '_';
            let words: BTreeSet<_> = conditions.split(|c| !is_word(c)).collect();
            for row in rows(marker).1 {
                assert!(
                    words.contains(row.name),
                    "{marker}: no condition has {}",
                    row.name
                );
                if marker.starts_with("functions: ") {
                    assert!(listed.insert(row.name), "{} is there twice", row.name);
                }
            }
        }
    }
    let objects = OBJECTS.iter().map(|object| object.0);
    for object in objects.chain(["url", "time", "body", "vendor"]) {
        assert!(markers.contains(&format!("table: {object}")), "{object}");
    }
    let functions: BTreeSet<_> = FUNCTIONS.iter().map(|function| function.name).collect();
    assert_eq!(listed, functions);
}
