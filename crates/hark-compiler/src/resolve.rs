//! Reads rule files, follows `include`, and gives every file-level name a meaning.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::{fmt, fs, io};

use hark_syntax::ast::{Const, ExprKind, External, ExternalType, Item, Name, StrLit};
use hark_syntax::span::{SourceMap, Span};
use hark_syntax::{Diagnostic, Severity, ast};

use crate::cursor::{Item as Known, ItemKind, Probe, one_line};
use crate::pattern::compile_regex;
use crate::program::{self, Program, Scope};
use crate::typeck::{Checker, Context};
use crate::types::{Extension, Type};

/// Compiles rule files.
///
/// # Examples
///
/// ```
/// use hark_compiler::Compiler;
///
/// let compiler = Compiler::new();
/// let compiled = compiler.compile_str("a.hark", "rule slow { condition: time > 2s }").unwrap();
/// assert_eq!(compiled.program.rules.len(), 1);
///
/// let rejected = compiler.compile_str("b.hark", "rule bad { condition: tme > 2s }").unwrap_err();
/// assert!(rejected.to_string().contains("b.hark:1:23: error: unknown name `tme`"));
/// ```
#[derive(Debug, Clone)]
pub struct Compiler {
    extensions: Vec<Extension>,
    max_include_depth: usize,
    max_loop_nesting: usize,
}

impl Default for Compiler {
    fn default() -> Self {
        Self {
            extensions: Vec::new(),
            max_include_depth: 16,
            max_loop_nesting: 4,
        }
    }
}

/// The result of compiling rules that have no errors.
#[derive(Debug, Clone)]
pub struct Compiled {
    /// The rules.
    pub program: Program,

    /// Warnings about them.
    pub warnings: Vec<Diagnostic>,

    /// The files they came from, for showing the warnings.
    pub sources: SourceMap,
}

/// Rules that have errors.
#[derive(Debug, Clone)]
pub struct Rejected {
    /// The errors, and any warnings.
    pub diagnostics: Vec<Diagnostic>,

    /// The files they came from.
    pub sources: SourceMap,
}

impl fmt::Display for Rejected {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index > 0 {
                f.write_str("\n")?;
            }
            f.write_str(&diagnostic.render(&self.sources))?;
        }
        Ok(())
    }
}

impl std::error::Error for Rejected {}

/// Why a rule file could not be compiled.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The file could not be read.
    #[error("cannot read {}: {source}", path.display())]
    Io {
        /// The file.
        path: PathBuf,

        /// What went wrong.
        source: io::Error,
    },

    /// The rules have errors.
    #[error(transparent)]
    Rejected(Box<Rejected>),
}

impl Compiler {
    /// Creates a compiler with the default limits and no extensions.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Lets rules import an extension.
    #[must_use]
    pub fn extension(mut self, extension: Extension) -> Self {
        self.extensions.push(extension);
        self
    }

    /// Sets how deeply files may include each other. The default is 16.
    #[must_use]
    pub const fn max_include_depth(mut self, depth: usize) -> Self {
        self.max_include_depth = depth;
        self
    }

    /// Sets the loop nesting above which a rule gets a warning. The default is 4. The
    /// limit itself is enforced when scanning, and SHOULD be set to the same value there.
    #[must_use]
    pub const fn max_loop_nesting(mut self, depth: usize) -> Self {
        self.max_loop_nesting = depth;
        self
    }

    /// Compiles a rule file and the files it includes.
    ///
    /// # Errors
    ///
    /// Returns an error if the file cannot be read, or if any rule has an error.
    pub fn compile_file(&self, path: &Path) -> Result<Compiled, Error> {
        let read = |source| Error::Io {
            path: path.to_owned(),
            source,
        };
        let text = fs::read_to_string(path).map_err(read)?;
        let canonical = path.canonicalize().map_err(read)?;
        self.compile(
            &path.display().to_string(),
            text,
            Some(canonical),
            Files::Disk,
        )
        .map_err(|rejected| Error::Rejected(Box::new(rejected)))
    }

    /// Compiles rules held in memory. `name` is used in messages, and an `include` is
    /// resolved as if a file of that name existed.
    ///
    /// # Errors
    ///
    /// Returns the errors in the rules, if there are any.
    pub fn compile_str(&self, name: &str, text: &str) -> Result<Compiled, Rejected> {
        self.compile(name, text.to_owned(), None, Files::Disk)
    }

    /// Compiles rules held in memory, and gets the files they include from `load` rather
    /// than from disk.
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
    pub fn compile_with(
        &self,
        name: &str,
        text: &str,
        load: impl Fn(&str) -> io::Result<String>,
    ) -> Result<Compiled, Rejected> {
        let name = join("", name);
        let main = Some(PathBuf::from(&name));
        self.compile(&name, text.to_owned(), main, Files::Host(&load))
    }

    fn compile(
        &self,
        name: &str,
        text: String,
        canonical: Option<PathBuf>,
        files: Files<'_>,
    ) -> Result<Compiled, Rejected> {
        let mut resolver = Resolver::new(self, files, canonical);
        resolver.file(Path::new(name), text, 0);
        let State {
            program,
            mut diagnostics,
            ..
        } = resolver.state;
        diagnostics.sort_by_key(|diagnostic| (diagnostic.span.file.0, diagnostic.span.start));
        let sources = resolver.sources;
        if diagnostics.iter().any(|d| d.severity == Severity::Error) {
            return Err(Rejected {
                diagnostics,
                sources,
            });
        }
        Ok(Compiled {
            program,
            warnings: diagnostics,
            sources,
        })
    }
}

impl Compiler {
    /// Checks the rules for the sake of `probe` alone.
    pub(crate) fn probe(
        &self,
        name: &str,
        text: &str,
        probe: Probe,
        load: &dyn Fn(&str) -> io::Result<String>,
    ) -> Probe {
        let name = join("", name);
        let main = Some(PathBuf::from(&name));
        let mut resolver = Resolver::new(self, Files::Host(load), main);
        let probe = resolver.state.probe.insert(probe);
        probe.file = join("", &probe.file);
        resolver.file(Path::new(&name), text.to_owned(), 0);
        let probe = resolver.state.probe.take();
        probe.expect("nothing else takes it")
    }
}

/// Where included files come from.
#[derive(Clone, Copy)]
enum Files<'a> {
    Disk,
    Host(&'a dyn Fn(&str) -> io::Result<String>),
}

impl Files<'_> {
    /// The path of `target` when the file `from` includes it.
    fn path(self, from: &Path, target: &str) -> PathBuf {
        match self {
            Self::Disk => from.parent().unwrap_or_else(|| Path::new("")).join(target),
            Self::Host(_) => join(&from.to_string_lossy(), target).into(),
        }
    }

    /// The path that a file has however it is reached.
    fn canonical(self, path: &Path) -> io::Result<PathBuf> {
        match self {
            Self::Disk => path.canonicalize(),
            Self::Host(_) => Ok(path.to_owned()),
        }
    }

    fn read(self, path: &Path) -> io::Result<String> {
        match self {
            Self::Disk => fs::read_to_string(path),
            Self::Host(load) => load(&path.to_string_lossy()),
        }
    }
}

/// The path of `target` when the file `from` includes it. Works on the text alone, so the
/// result is the same on every system.
fn join(from: &str, target: &str) -> String {
    let directory = from.rfind('/').map_or("", |end| &from[..=end]);
    let path = if target.starts_with('/') {
        target.to_owned()
    } else {
        format!("{directory}{target}")
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if parts.last().is_some_and(|last| *last != "..") => {
                parts.pop();
            }
            // Nothing is above the root.
            ".." if path.starts_with('/') => {}
            part => parts.push(part),
        }
    }
    let root = if path.starts_with('/') { "/" } else { "" };
    format!("{root}{}", parts.join("/"))
}

/// What a file-level name stands for.
#[derive(Debug, Clone)]
pub(crate) enum Symbol {
    Constant(usize, Type),
    Regex(usize),
    External(usize, Type),
    Rule(usize, Scope),
    Extension(usize),
}

/// What the rules read so far have defined.
#[derive(Debug, Default)]
pub(crate) struct State {
    pub(crate) program: Program,
    pub(crate) symbols: HashMap<String, Symbol>,
    pub(crate) diagnostics: Vec<Diagnostic>,

    /// For each rule, how long a chain of references it starts.
    pub(crate) reference_depths: Vec<usize>,

    /// What an editor wants to know. With it, only the answer matters: errors are not
    /// shown, and what they would hide is checked regardless.
    pub(crate) probe: Option<Probe>,
}

struct Resolver<'a> {
    compiler: &'a Compiler,
    files: Files<'a>,
    sources: SourceMap,
    included: HashSet<PathBuf>,
    state: State,
}

impl<'a> Resolver<'a> {
    fn new(compiler: &'a Compiler, files: Files<'a>, main: Option<PathBuf>) -> Self {
        Self {
            compiler,
            files,
            sources: SourceMap::new(),
            included: main.into_iter().collect(),
            state: State::default(),
        }
    }

    fn error(&mut self, span: Span, message: impl Into<String>) {
        self.state
            .diagnostics
            .push(Diagnostic::error(span, message));
    }

    fn file(&mut self, path: &Path, text: String, depth: usize) {
        let id = self.sources.add(path.display().to_string(), text);
        let text = self.sources.text(id);
        let file = if let Some(probe) = &mut self.state.probe {
            let (text, cursor) = match probe.enter(id, &path.to_string_lossy(), text) {
                Some((text, cursor)) => (Cow::Owned(text), Some(cursor)),
                None => (Cow::Borrowed(text), None),
            };
            let partial = hark_syntax::parse_partly(id, &text, cursor);
            probe.words.extend(partial.words);
            partial.file
        } else {
            match hark_syntax::parse(id, text) {
                Ok(file) => file,
                Err(errors) => {
                    self.state.diagnostics.extend(errors);
                    return;
                }
            }
        };
        for item in file.items {
            match item {
                Item::Include(target) => self.include(path, &target, depth),
                Item::Import(name) => self.import(&name),
                Item::Const(constant) => self.constant(&constant),
                Item::External(external) => self.external(&external),
                Item::Rule(rule) => self.rule(&rule),
            }
        }
    }

    fn include(&mut self, from: &Path, target: &StrLit, depth: usize) {
        if depth >= self.compiler.max_include_depth {
            let limit = self.compiler.max_include_depth;
            self.error(
                target.span,
                format!("files include each other more than {limit} deep"),
            );
            return;
        }
        let Ok(name) = std::str::from_utf8(&target.value) else {
            self.error(target.span, "the file name is not UTF-8");
            return;
        };
        let path = self.files.path(from, name);
        let text = self.files.canonical(&path).and_then(|canonical| {
            // A second time has no effect, which also ends a cycle.
            let is_new = self.included.insert(canonical);
            is_new.then(|| self.files.read(&path)).transpose()
        });
        match text {
            Ok(Some(text)) => self.file(&path, text, depth + 1),
            Ok(None) => {}
            Err(error) => {
                self.error(
                    target.span,
                    format!("cannot read {}: {error}", path.display()),
                );
            }
        }
    }

    fn import(&mut self, name: &StrLit) {
        let text = String::from_utf8_lossy(&name.value).into_owned();
        let extensions = &self.compiler.extensions;
        match extensions
            .iter()
            .position(|extension| extension.name == text)
        {
            Some(_) if matches!(self.state.symbols.get(&text), Some(Symbol::Extension(_))) => {}
            Some(index) => {
                let name = Name {
                    text,
                    span: name.span,
                };
                self.define(&name, Symbol::Extension(index));
            }
            None => self.error(name.span, format!("no extension is named `{text}`")),
        }
    }

    fn define(&mut self, name: &Name, symbol: Symbol) {
        if self.state.symbols.contains_key(&name.text) {
            self.error(name.span, format!("`{}` is already defined", name.text));
        } else {
            self.state.symbols.insert(name.text.clone(), symbol);
        }
    }

    /// Notes how a name was defined, for an editor. `rest` ends the definition.
    fn note(&mut self, name: &Name, kind: ItemKind, keyword: &str, rest: Option<Span>) {
        let Some(probe) = &mut self.state.probe else {
            return;
        };
        let span = rest.map_or(name.span, |rest| name.span.to(rest));
        let source = self.sources.text(span.file).get(span.start..span.end);
        let detail = format!("{keyword} {}", one_line(source.unwrap_or(&name.text)));
        let known = Known::new(&name.text, kind, detail, "");
        // Of two definitions, the first is the one that counts.
        probe.definitions.entry(name.text.clone()).or_insert(known);
    }

    fn checker(&mut self) -> Checker<'_> {
        Checker::new(
            &mut self.state,
            &self.compiler.extensions,
            self.compiler.max_loop_nesting,
        )
    }

    fn constant(&mut self, constant: &Const) {
        let value = Some(constant.value.span);
        self.note(&constant.name, ItemKind::Constant, "const", value);
        if let ExprKind::Regex(literal) = &constant.value.kind {
            match compile_regex(literal) {
                Ok(regex) => {
                    self.state.program.regexes.push(regex);
                    let index = self.state.program.regexes.len() - 1;
                    self.define(&constant.name, Symbol::Regex(index));
                }
                Err(error) => self.state.diagnostics.push(error),
            }
            return;
        }
        let checked = self.checker().value(&constant.value, Context::Constant);
        // After an error the name still gets a meaning, so that using it is not one more.
        let (value, ty) = checked.unwrap_or((program::Expr::Bool(false), Type::Dynamic));
        self.state.program.constants.push(value);
        let index = self.state.program.constants.len() - 1;
        self.define(&constant.name, Symbol::Constant(index, ty));
    }

    fn external(&mut self, external: &External) {
        let ty = match external.ty {
            ExternalType::String => Type::String,
            ExternalType::Number => Type::Number,
            ExternalType::Bool => Type::Bool,
            ExternalType::List => Type::list(Type::Dynamic),
        };
        let default = external.default.as_ref().and_then(|expr| {
            let (value, found) = self.checker().value(expr, Context::Constant)?;
            if !found.can_be(&ty) {
                let declared = external.ty;
                self.error(expr.span, format!("expected a {declared}, found {found}"));
            }
            Some(value)
        });
        self.state.program.externals.push(program::External {
            name: external.name.text.clone(),
            ty: external.ty,
            default,
        });
        let index = self.state.program.externals.len() - 1;
        let default = external.default.as_ref().map(|default| default.span);
        let keyword = format!("external {}", external.ty);
        self.note(&external.name, ItemKind::External, &keyword, default);
        self.define(&external.name, Symbol::External(index, ty));
    }

    fn rule(&mut self, rule: &ast::Rule) {
        let index = self.state.program.rules.len();
        self.checker().rule(rule);
        if let Some(probe) = &mut self.state.probe {
            let known = describe_rule(rule);
            let name = rule.name.text.clone();
            probe.definitions.entry(name).or_insert(known);
        }
        self.define(&rule.name, Symbol::Rule(index, rule.scope));
    }
}

/// What an editor shows for a rule.
fn describe_rule(rule: &ast::Rule) -> Known {
    let mut detail = String::new();
    for (is_set, word) in [(rule.global, "global "), (rule.private, "private ")] {
        if is_set {
            detail.push_str(word);
        }
    }
    detail.push_str("rule ");
    detail.push_str(&rule.name.text);
    for (index, tag) in rule.tags.iter().enumerate() {
        detail.push_str(if index == 0 { " : " } else { " " });
        detail.push_str(&tag.text);
    }
    let description = rule.meta.iter().find_map(|(name, value)| match value {
        ast::MetaValue::String(text) if name.text == "description" => {
            Some(String::from_utf8_lossy(&text.value).into_owned())
        }
        _ => None,
    });
    let doc = match rule.scope {
        Scope::Entry => description.unwrap_or_default(),
        scope => {
            let tests = format!("Tests a whole {scope}.");
            description.map_or(tests.clone(), |text| format!("{text}\n\n{tests}"))
        }
    };
    Known::new(&rule.name.text, ItemKind::Rule, detail, doc)
}

#[cfg(test)]
mod tests {
    use super::join;

    #[test]
    fn paths_join_as_text() {
        for (from, target, path) in [
            ("main.hark", "a.hark", "a.hark"),
            ("lib/a.hark", "./b.hark", "lib/b.hark"),
            ("lib/a.hark", "../main.hark", "main.hark"),
            ("lib/x/a.hark", "../..//./b.hark", "b.hark"),
            ("a.hark", "../b.hark", "../b.hark"),
            ("../a.hark", "../b.hark", "../../b.hark"),
            ("lib/a.hark", "/b.hark", "/b.hark"),
            ("/a.hark", "../../b.hark", "/b.hark"),
        ] {
            assert_eq!(join(from, target), path, "{from} includes {target}");
        }
    }
}
