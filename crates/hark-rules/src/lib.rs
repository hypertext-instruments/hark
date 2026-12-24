//! HARK does for HTTP Archive (HAR) files what
//! [YARA](https://virustotal.github.io/yara-x/) does for binaries. A rule names some
//! patterns, states a condition over them, and reports every place the condition holds.
//!
//! This crate is the stable interface to the language. The crates it is built from,
//! `hark-syntax`, `hark-har`, `hark-compiler` and `hark-engine`, can change at any time.
//!
//! # Examples
//!
//! ```
//! use hark::{Compiler, Har, Limits};
//!
//! let rules = Compiler::new().compile_str(
//!     "rules.hark",
//!     r#"
//!     external list OWN_DOMAINS = ["shop.example"]
//!
//!     rule token_sent_elsewhere : secret {
//!       patterns:
//!         $jwt = /eyJ[\w-]+\.eyJ[\w-]+\.[\w-]*/ redact in request.url
//!       condition:
//!         $jwt and not in_domain(request.url.host, OWN_DOMAINS)
//!     }
//!     "#,
//! )?;
//!
//! let har = br#"{"log": {"entries": [
//!     {"request": {"url": "https://stats.example.net/?t=eyJhIjoxfQ.eyJiIjoyfQ.c2ln"}}
//! ]}}"#;
//! let har = Har::load(har, Limits::default())?;
//!
//! let report = rules.scanner().scan(&har);
//! assert_eq!(report.matches[0].rule, "token_sent_elsewhere");
//! assert!(report.matches[0].matches[0].text.starts_with("sha256:"));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

use std::io;
use std::path::Path;
use std::sync::Arc;

pub use hark_compiler::cursor::{Completions, Cursor, Description, Item, ItemKind};
pub use hark_compiler::program::{ExternalType, MetaValue, Scope};
pub use hark_compiler::{Error, Rejected, Type};
pub use hark_engine::{
    Error as ScannerError, Limit, Limits, Match, Meta, PatternMatch, Report, RuleError, Scanner,
    Value,
};
pub use hark_har::{Error as HarError, Warning};
pub use hark_syntax::span::{Location, SourceMap, Span};
pub use hark_syntax::{Diagnostic, Severity};

use hark_compiler::program::Program;
use hark_engine::{HostFunction, HostFunctions};

/// Compiles rule files.
#[derive(Clone, Default)]
pub struct Compiler {
    inner: hark_compiler::Compiler,
    functions: HostFunctions,
}

impl std::fmt::Debug for Compiler {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.inner.fmt(f)
    }
}

impl Compiler {
    /// Creates a compiler with the default limits and no extensions.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets how deeply files may include each other. The default is 16.
    #[must_use]
    pub fn max_include_depth(mut self, depth: usize) -> Self {
        self.inner = self.inner.max_include_depth(depth);
        self
    }

    /// Sets the loop nesting above which a rule gets a warning. It SHOULD be the same as
    /// [`Limits::loop_nesting`], which is what stops the rule.
    #[must_use]
    pub fn max_loop_nesting(mut self, depth: usize) -> Self {
        self.inner = self.inner.max_loop_nesting(depth);
        self
    }

    /// Lets rules import an extension.
    #[must_use]
    pub fn extension(mut self, extension: Extension) -> Self {
        for (name, function) in extension.functions {
            let key = (extension.signatures.name.clone(), name);
            self.functions.insert(key, function);
        }
        self.inner = self.inner.extension(extension.signatures);
        self
    }

    /// Compiles a rule file and the files it includes.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read, or if any rule has an error.
    pub fn compile_file(&self, path: impl AsRef<Path>) -> Result<Rules, Error> {
        let compiled = self.inner.compile_file(path.as_ref())?;
        Ok(self.rules(compiled))
    }

    /// Compiles rules held in memory. `name` is used in messages, and an `include` is
    /// resolved as if a file of that name existed.
    ///
    /// # Errors
    ///
    /// Returns the errors in the rules, if there are any.
    pub fn compile_str(&self, name: &str, text: &str) -> Result<Rules, Rejected> {
        let compiled = self.inner.compile_str(name, text)?;
        Ok(self.rules(compiled))
    }

    /// Compiles rules held in memory, and gets the files they include from `load` rather
    /// than from disk. This is how to use `include` in a browser, or to keep rules in a
    /// database.
    ///
    /// `load` is given a path relative to the same place as `name`, with `/` between its
    /// parts and with `.` and `..` worked out: `lib/b.hark`, when `lib/a.hark` includes
    /// `./b.hark`. A path that leads out of that place still starts with `..`, and an
    /// absolute one with `/`.
    ///
    /// # Errors
    ///
    /// Returns the errors in the rules, if there are any. A file that `load` fails to get
    /// is one of them.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::collections::HashMap;
    /// use std::io::ErrorKind;
    ///
    /// use hark::Compiler;
    ///
    /// let files = HashMap::from([
    ///     ("lib/common.hark", "private rule failed { condition: response.status >= 400 }"),
    /// ]);
    /// let rules = Compiler::new().compile_with(
    ///     "main.hark",
    ///     r#"include "lib/common.hark" rule slow_failure { condition: failed and time > 2s }"#,
    ///     |path| Ok((*files.get(path).ok_or(ErrorKind::NotFound)?).to_owned()),
    /// )?;
    /// assert_eq!(rules.names().collect::<Vec<_>>(), ["failed", "slow_failure"]);
    /// # Ok::<(), hark::Rejected>(())
    /// ```
    pub fn compile_with(
        &self,
        name: &str,
        text: &str,
        load: impl Fn(&str) -> io::Result<String>,
    ) -> Result<Rules, Rejected> {
        let compiled = self.inner.compile_with(name, text, load)?;
        Ok(self.rules(compiled))
    }

    /// What could stand at a cursor, for an editor. The rules need not be finished or
    /// correct. `name`, `text` and `load` are as in [`Self::compile_with`].
    ///
    /// Returns `None` where there is nothing to suggest.
    ///
    /// # Examples
    ///
    /// ```
    /// use std::io::ErrorKind;
    ///
    /// use hark::{Compiler, Cursor};
    ///
    /// let text = "rule cookies { condition: for any c in response.cookies : ( c.";
    /// let cursor = Cursor { file: "a.hark", offset: text.len() };
    /// let completions = Compiler::new()
    ///     .complete_with("a.hark", text, cursor, |_| Err(ErrorKind::NotFound.into()))
    ///     .unwrap();
    /// assert!(completions.items.iter().any(|item| item.detail == "httpOnly: bool"));
    /// ```
    #[must_use]
    pub fn complete_with(
        &self,
        name: &str,
        text: &str,
        cursor: Cursor<'_>,
        load: impl Fn(&str) -> io::Result<String>,
    ) -> Option<Completions> {
        self.inner.complete_with(name, text, cursor, load)
    }

    /// What the word at a cursor is, for an editor. The rules need not be finished or
    /// correct. `name`, `text` and `load` are as in [`Self::compile_with`].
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
        self.inner.describe_with(name, text, cursor, load)
    }

    fn rules(&self, compiled: hark_compiler::Compiled) -> Rules {
        Rules {
            program: compiled.program,
            warnings: compiled.warnings,
            sources: compiled.sources,
            functions: self.functions.clone(),
        }
    }
}

/// Compiled rules. They can be shared between threads.
#[derive(Clone)]
pub struct Rules {
    program: Program,
    warnings: Vec<Diagnostic>,
    sources: SourceMap,
    functions: HostFunctions,
}

impl std::fmt::Debug for Rules {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rules")
            .field("names", &self.names().collect::<Vec<_>>())
            .finish_non_exhaustive()
    }
}

impl Rules {
    /// The names of the rules, in source order. Private rules are included.
    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.program.rules.iter().map(|rule| rule.name.as_str())
    }

    /// The external values that the rules declare, and their types.
    pub fn externals(&self) -> impl Iterator<Item = (&str, ExternalType)> {
        let externals = self.program.externals.iter();
        externals.map(|external| (external.name.as_str(), external.ty))
    }

    /// Warnings about the rules.
    #[must_use]
    pub fn warnings(&self) -> &[Diagnostic] {
        &self.warnings
    }

    /// The files the rules came from, for [`Diagnostic::render`].
    #[must_use]
    pub const fn sources(&self) -> &SourceMap {
        &self.sources
    }

    /// Creates a scanner with the default limits.
    #[must_use]
    #[expect(clippy::missing_panics_doc, reason = "it cannot happen")]
    pub fn scanner(&self) -> Scanner<'_> {
        // The compiler accepts only functions of extensions it was given, and those come
        // with their implementations.
        Scanner::with_functions(&self.program, &self.functions)
            .expect("every declared host function has an implementation")
    }
}

/// A loaded HAR file.
#[derive(Debug, Clone)]
pub struct Har(hark_har::Har);

impl Har {
    /// Loads a HAR file.
    ///
    /// # Errors
    ///
    /// Returns an error if the bytes are not UTF-8 JSON, nest more than
    /// [`Limits::json_nesting`] levels, or have no `log.entries` array.
    pub fn load(bytes: &[u8], limits: Limits) -> Result<Self, HarError> {
        let options = hark_har::LoadOptions {
            max_nesting: limits.json_nesting,
        };
        hark_har::Har::from_slice(bytes, options).map(Self)
    }

    /// Problems that did not stop the file from loading.
    #[must_use]
    pub fn warnings(&self) -> &[Warning] {
        self.0.warnings()
    }

    /// The number of entries.
    #[must_use]
    pub fn entry_count(&self) -> usize {
        self.0.entries().len()
    }
}

/// Lets [`Scanner::scan`] take a [`Har`].
impl std::ops::Deref for Har {
    type Target = hark_har::Har;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

/// Functions that a host adds to the language, for rules that `import` them.
///
/// # Examples
///
/// ```
/// use hark::{Compiler, Extension, Har, Limits, Type, Value};
///
/// let text = Extension::new("text").function(
///     "reversed",
///     [Type::String],
///     Type::String,
///     |args| args[0].as_text().map(|text| text.iter().rev().copied().collect::<Vec<u8>>()).into(),
/// );
/// let rules = Compiler::new().extension(text).compile_str(
///     "a.hark",
///     r#"import "text" rule r { condition: text.reversed(request.method) == "TEG" }"#,
/// )?;
/// let har = Har::load(
///     br#"{"log": {"entries": [{"request": {"method": "GET"}}]}}"#,
///     Limits::default(),
/// )?;
/// assert_eq!(rules.scanner().scan(&har).matches.len(), 1);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone)]
pub struct Extension {
    signatures: hark_compiler::Extension,
    functions: Vec<(String, HostFunction)>,
}

impl std::fmt::Debug for Extension {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.signatures.fmt(f)
    }
}

impl Extension {
    /// Creates an extension with no functions.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            signatures: hark_compiler::Extension {
                name: name.into(),
                functions: Vec::new(),
            },
            functions: Vec::new(),
        }
    }

    /// Adds a function.
    ///
    /// It is called with as many arguments as `params`, none of them
    /// [`Value::Undefined`]. An argument has the declared type unless the rule passed a
    /// dynamic value. The function MUST NOT have side effects: how often it is called is
    /// not specified.
    #[must_use]
    pub fn function(
        mut self,
        name: impl Into<String>,
        params: impl IntoIterator<Item = Type>,
        returns: Type,
        call: impl Fn(&[Value]) -> Value + Send + Sync + 'static,
    ) -> Self {
        let name = name.into();
        self.signatures
            .functions
            .push(hark_compiler::ExtensionFunction {
                name: name.clone(),
                params: params.into_iter().collect(),
                returns,
            });
        self.functions.push((name, Arc::new(call)));
        self
    }
}

/// Formats a rule file: indentation, spacing and blank lines. Comments and line breaks
/// stay where they are.
///
/// # Errors
///
/// Returns the syntax errors of a file that does not parse.
pub fn format(name: &str, text: &str) -> Result<String, Rejected> {
    let mut sources = SourceMap::new();
    let file = sources.add(name, text);
    hark_syntax::format::format(file, text).map_err(|diagnostics| Rejected {
        diagnostics,
        sources,
    })
}

const _: fn() = || {
    fn shareable<T: Send + Sync>() {}
    shareable::<Rules>();
    shareable::<Har>();
    shareable::<Scanner<'_>>();
};

/// Runs the examples in the book.
#[cfg(doctest)]
#[doc = include_str!("../../../book/src/embedding/rust.md")]
struct Book;
