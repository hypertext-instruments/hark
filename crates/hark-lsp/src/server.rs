//! The state of a session, and what happens on each message.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, io};

use hark::{Compiler, Cursor, Diagnostic, Item, ItemKind, Severity, SourceMap};
use lsp_server::{Connection, ErrorCode, Message, Notification, Request, RequestId, Response};
use lsp_types::notification::{
    DidChangeTextDocument, DidChangeWatchedFiles, DidCloseTextDocument, DidOpenTextDocument,
    DidSaveTextDocument, Exit, Notification as _, PublishDiagnostics,
};
use lsp_types::request::{
    Completion, Formatting, HoverRequest, RegisterCapability, Request as _, Shutdown,
};
use lsp_types::{
    CompletionItem, CompletionItemKind, CompletionOptions, CompletionParams, CompletionTextEdit,
    DiagnosticSeverity, DidChangeTextDocumentParams, DidChangeWatchedFilesRegistrationOptions,
    DidCloseTextDocumentParams, DidOpenTextDocumentParams, DocumentFormattingParams, Documentation,
    FileSystemWatcher, GlobPattern, Hover, HoverContents, HoverParams, HoverProviderCapability,
    InitializeParams, InitializeResult, MarkupContent, MarkupKind, OneOf, PublishDiagnosticsParams,
    Range, Registration, RegistrationParams, ServerCapabilities, ServerInfo,
    TextDocumentPositionParams, TextDocumentSyncCapability, TextDocumentSyncKind, TextEdit, Uri,
};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::text::{Encoding, difference, offset, position};
use crate::{Error, uri};

/// A file that is open in the editor.
struct Document {
    uri: Uri,
    version: i32,
    text: String,
}

/// What compiling one open document found.
struct Check {
    /// The paths of the files that it includes.
    includes: BTreeSet<String>,

    /// Each problem, with the path of the file that it is in.
    problems: Vec<(String, lsp_types::Diagnostic)>,
}

struct Server<'a> {
    connection: &'a Connection,
    compiler: &'a Compiler,
    encoding: Encoding,

    /// By path, or by URI if it is not a file.
    documents: BTreeMap<String, Document>,

    /// What the editor shows for files that are not open, by path.
    closed: BTreeMap<String, Vec<lsp_types::Diagnostic>>,

    /// For each open document that is checked as a part of another, that other one.
    wholes: BTreeMap<String, String>,
}

pub(crate) fn serve(connection: &Connection, compiler: &Compiler) -> Result<(), Error> {
    let protocol = |error: lsp_server::ProtocolError| Error::Protocol(error.to_string());
    let (id, params) = connection.initialize_start().map_err(protocol)?;
    let params: InitializeParams =
        serde_json::from_value(params).map_err(|error| Error::Protocol(error.to_string()))?;
    let general = params.capabilities.general.as_ref();
    let encoding =
        Encoding::choose(general.and_then(|general| general.position_encodings.as_deref()));
    let result = InitializeResult {
        capabilities: ServerCapabilities {
            position_encoding: Some(encoding.kind()),
            text_document_sync: Some(TextDocumentSyncCapability::Kind(TextDocumentSyncKind::FULL)),
            document_formatting_provider: Some(OneOf::Left(true)),
            hover_provider: Some(HoverProviderCapability::Simple(true)),
            completion_provider: Some(CompletionOptions {
                trigger_characters: Some([".", "$", "#", "@"].map(str::to_owned).to_vec()),
                ..CompletionOptions::default()
            }),
            ..ServerCapabilities::default()
        },
        server_info: Some(ServerInfo {
            name: "hark".to_owned(),
            version: Some(env!("CARGO_PKG_VERSION").to_owned()),
        }),
    };
    connection
        .initialize_finish(id, json(&result))
        .map_err(protocol)?;

    let mut server = Server {
        connection,
        compiler,
        encoding,
        documents: BTreeMap::new(),
        closed: BTreeMap::new(),
        wholes: BTreeMap::new(),
    };
    let workspace = params.capabilities.workspace.as_ref();
    let watching = workspace.and_then(|workspace| workspace.did_change_watched_files.as_ref());
    if watching.and_then(|watching| watching.dynamic_registration) == Some(true) {
        server.watch_files();
    }
    server.run()
}

impl Server<'_> {
    fn run(&mut self) -> Result<(), Error> {
        let mut changed = false;
        let mut stopping = false;
        loop {
            // Someone who types fast sends changes faster than anyone needs the results.
            if changed && self.connection.receiver.is_empty() {
                self.check();
                changed = false;
            }
            let Ok(message) = self.connection.receiver.recv() else {
                return Err(Error::Protocol("it left without an `exit`".to_owned()));
            };
            match message {
                Message::Request(request) if request.method == Shutdown::METHOD => {
                    stopping = true;
                    self.send(Response::new_ok(request.id, ()));
                }
                Message::Request(request) => {
                    let response = self.answer(request);
                    self.send(response);
                }
                Message::Notification(notification) if notification.method == Exit::METHOD => {
                    if stopping {
                        return Ok(());
                    }
                    return Err(Error::Protocol("`exit` came before `shutdown`".to_owned()));
                }
                Message::Notification(notification) => changed |= self.notice(notification),
                Message::Response(response) => {
                    if let Err(error) = response.response_result {
                        log::warn!("the editor refused a request: {}", error.message);
                    }
                }
            }
        }
    }

    fn send(&self, message: impl Into<Message>) {
        // This fails only once the editor is gone, and then `run` ends as well.
        if let Err(error) = self.connection.sender.send(message.into()) {
            log::warn!("cannot reach the editor: {error}");
        }
    }

    /// Asks for a notice when a rule file changes on disk, since it may be an included one.
    fn watch_files(&self) {
        let options = DidChangeWatchedFilesRegistrationOptions {
            watchers: vec![FileSystemWatcher {
                glob_pattern: GlobPattern::String("**/*.hark".to_owned()),
                kind: None,
            }],
        };
        let params = RegistrationParams {
            registrations: vec![Registration {
                id: "rule-files".to_owned(),
                method: DidChangeWatchedFiles::METHOD.to_owned(),
                register_options: Some(json(&options)),
            }],
        };
        let id = RequestId::from("watch".to_owned());
        self.send(Request::new(
            id,
            RegisterCapability::METHOD.to_owned(),
            params,
        ));
    }

    fn answer(&self, request: Request) -> Response {
        match request.method.as_str() {
            Formatting::METHOD => reply(request, |params: DocumentFormattingParams| {
                self.format(&params.text_document.uri)
            }),
            Completion::METHOD => reply(request, |params: CompletionParams| {
                self.complete(&params.text_document_position)
            }),
            HoverRequest::METHOD => reply(request, |params: HoverParams| {
                self.hover(&params.text_document_position_params)
            }),
            method => {
                let message = format!("`{method}` is not supported");
                Response::new_err(request.id, ErrorCode::MethodNotFound as i32, message)
            }
        }
    }

    fn complete(&self, at: &TextDocumentPositionParams) -> Option<Vec<CompletionItem>> {
        let (text, found) = self.ask(at, |name, text, cursor| {
            self.compiler
                .complete_with(name, text, cursor, |path| self.load(path))
        })?;
        let range = self.range(text, found.range.start, found.range.end);
        let item = |(index, item): (usize, Item)| CompletionItem {
            kind: Some(completion_kind(item.kind)),
            // Editors sort by the label if they are not told otherwise.
            sort_text: Some(format!("{index:04}")),
            text_edit: Some(CompletionTextEdit::Edit(TextEdit {
                range,
                new_text: item.name.clone(),
            })),
            detail: (item.kind != ItemKind::Keyword).then(|| {
                // The list already shows the name.
                let ty = item.detail.strip_prefix(&item.name);
                let ty = ty.and_then(|rest| rest.strip_prefix(": "));
                ty.unwrap_or(&item.detail).to_owned()
            }),
            documentation: (!item.doc.is_empty())
                .then(|| Documentation::MarkupContent(markdown(item.doc))),
            label: item.name,
            ..CompletionItem::default()
        };
        Some(found.items.into_iter().enumerate().map(item).collect())
    }

    fn hover(&self, at: &TextDocumentPositionParams) -> Option<Hover> {
        let (text, found) = self.ask(at, |name, text, cursor| {
            self.compiler
                .describe_with(name, text, cursor, |path| self.load(path))
        })?;
        let Item { detail, doc, .. } = found.item;
        let text_of_item = format!("```hark\n{detail}\n```\n\n{doc}");
        Some(Hover {
            contents: HoverContents::Markup(markdown(text_of_item.trim_end().to_owned())),
            range: Some(self.range(text, found.range.start, found.range.end)),
        })
    }

    /// Asks about a position in a document. If the document is a part of another, that one
    /// is asked first, because it may define what this one uses.
    fn ask<T>(
        &self,
        at: &TextDocumentPositionParams,
        ask: impl Fn(&str, &str, Cursor<'_>) -> Option<T>,
    ) -> Option<(&str, T)> {
        let key = key(&at.text_document.uri);
        let text = self.documents.get(&key)?.text.as_str();
        let cursor = Cursor {
            file: &key,
            offset: offset(text, at.position, self.encoding),
        };
        let whole = self.wholes.get(&key);
        let answer = whole
            .and_then(|whole| ask(whole, &self.documents.get(whole)?.text, cursor))
            .or_else(|| ask(&key, text, cursor))?;
        Some((text, answer))
    }

    /// The edits that format a document, or `None` if it has syntax errors, which the
    /// editor already shows.
    fn format(&self, uri: &Uri) -> Option<Vec<TextEdit>> {
        let key = key(uri);
        let text = &self.documents.get(&key)?.text;
        let formatted = hark::format(&key, text).ok()?;
        let edit = difference(text, &formatted).map(|(range, new_text)| TextEdit {
            range: self.range(text, range.start, range.end),
            new_text: new_text.to_owned(),
        });
        Some(edit.into_iter().collect())
    }

    fn range(&self, text: &str, start: usize, end: usize) -> Range {
        Range {
            start: position(text, start, self.encoding),
            end: position(text, end, self.encoding),
        }
    }

    /// Returns whether the rules may have changed.
    fn notice(&mut self, notification: Notification) -> bool {
        match notification.method.as_str() {
            DidOpenTextDocument::METHOD => {
                let Some(params) = read::<DidOpenTextDocumentParams>(notification) else {
                    return false;
                };
                let document = params.text_document;
                self.documents.insert(
                    key(&document.uri),
                    Document {
                        uri: document.uri,
                        version: document.version,
                        text: document.text,
                    },
                );
                true
            }
            DidChangeTextDocument::METHOD => {
                let Some(params) = read::<DidChangeTextDocumentParams>(notification) else {
                    return false;
                };
                let document = self.documents.get_mut(&key(&params.text_document.uri));
                // With full synchronization, each change is the whole text.
                let change = params.content_changes.into_iter().next_back();
                let (Some(document), Some(change)) = (document, change) else {
                    return false;
                };
                document.version = params.text_document.version;
                document.text = change.text;
                true
            }
            DidCloseTextDocument::METHOD => {
                let Some(params) = read::<DidCloseTextDocumentParams>(notification) else {
                    return false;
                };
                let closed = self.documents.remove(&key(&params.text_document.uri));
                if let Some(document) = closed {
                    self.publish(document.uri, None, Vec::new());
                }
                true
            }
            DidSaveTextDocument::METHOD | DidChangeWatchedFiles::METHOD => true,
            _ => false,
        }
    }

    fn publish(&self, uri: Uri, version: Option<i32>, diagnostics: Vec<lsp_types::Diagnostic>) {
        let params = PublishDiagnosticsParams {
            uri,
            diagnostics,
            version,
        };
        self.send(Notification::new(
            PublishDiagnostics::METHOD.to_owned(),
            params,
        ));
    }

    fn publish_closed(&self, path: &str, problems: Vec<lsp_types::Diagnostic>) {
        let Some(uri) = uri::from_path(path) else {
            return;
        };
        // It may have been opened since, and then this would hide its own problems.
        let document = self.documents.get(path);
        if document.is_none_or(|document| document.uri != uri) {
            self.publish(uri, None, problems);
        }
    }

    /// Compiles the open documents and shows what is wrong with them.
    fn check(&mut self) {
        let checks: BTreeMap<&str, Check> = self
            .documents
            .iter()
            .map(|(key, document)| (key.as_str(), self.compile(key, &document.text)))
            .collect();
        let mut open: BTreeMap<&str, Vec<lsp_types::Diagnostic>> =
            checks.keys().map(|key| (*key, Vec::new())).collect();
        let mut closed: BTreeMap<String, Vec<lsp_types::Diagnostic>> = BTreeMap::new();
        let mut wholes = BTreeMap::new();
        for (key, check) in &checks {
            if is_part(key, check, &checks) {
                let whole = checks.iter().find(|(other, its)| {
                    its.includes.contains(*key) && !is_part(other, its, &checks)
                });
                wholes.extend(whole.map(|(whole, _)| ((*key).to_owned(), (*whole).to_owned())));
                continue;
            }
            for (file, problem) in &check.problems {
                let shown = match open.get_mut(file.as_str()) {
                    Some(shown) => shown,
                    None => closed.entry(file.clone()).or_default(),
                };
                // Two documents may include the same file.
                if !shown.contains(problem) {
                    shown.push(problem.clone());
                }
            }
        }

        for (key, problems) in open {
            let document = &self.documents[key];
            self.publish(document.uri.clone(), Some(document.version), problems);
        }
        for path in self.closed.keys() {
            if !closed.contains_key(path) {
                self.publish_closed(path, Vec::new());
            }
        }
        for (path, problems) in &closed {
            if self.closed.get(path) != Some(problems) {
                self.publish_closed(path, problems.clone());
            }
        }
        self.closed = closed;
        self.wholes = wholes;
    }

    /// The text of an included file, as the editor has it if it is open there.
    fn load(&self, path: &str) -> io::Result<String> {
        match self.documents.get(path) {
            Some(document) => Ok(document.text.clone()),
            None => read_file(path),
        }
    }

    fn compile(&self, key: &str, text: &str) -> Check {
        let includes = RefCell::new(BTreeSet::new());
        let result = self.compiler.compile_with(key, text, |path| {
            includes.borrow_mut().insert(path.to_owned());
            self.load(path)
        });
        let problems = match &result {
            Ok(rules) => self.problems(key, rules.warnings(), rules.sources()),
            Err(rejected) => self.problems(key, &rejected.diagnostics, &rejected.sources),
        };
        Check {
            includes: includes.into_inner(),
            problems,
        }
    }

    fn problems(
        &self,
        key: &str,
        diagnostics: &[Diagnostic],
        sources: &SourceMap,
    ) -> Vec<(String, lsp_types::Diagnostic)> {
        let problem = |diagnostic: &Diagnostic| {
            let span = diagnostic.span;
            // The first file is the document, which the compiler may know by another name.
            let file = match span.file.0 {
                0 => key,
                _ => sources.locate(span).file,
            };
            let message = match &diagnostic.help {
                Some(help) => format!("{}\nhelp: {help}", diagnostic.message),
                None => diagnostic.message.clone(),
            };
            let shown = lsp_types::Diagnostic {
                range: self.range(sources.text(span.file), span.start, span.end),
                severity: Some(match diagnostic.severity {
                    Severity::Error => DiagnosticSeverity::ERROR,
                    Severity::Warning => DiagnosticSeverity::WARNING,
                }),
                source: Some("hark".to_owned()),
                message,
                ..lsp_types::Diagnostic::default()
            };
            (file.to_owned(), shown)
        };
        diagnostics.iter().map(problem).collect()
    }
}

/// Whether another open document includes this one. Then it is checked as a part of that
/// one, because it may use names that are defined there.
fn is_part(key: &str, check: &Check, checks: &BTreeMap<&str, Check>) -> bool {
    checks.iter().any(|(other, its)| {
        // Of documents that include each other, the first is the one that counts.
        its.includes.contains(key) && (!check.includes.contains(*other) || *other < key)
    })
}

/// What a document is known by.
fn key(uri: &Uri) -> String {
    uri::to_path(uri).unwrap_or_else(|| uri.as_str().to_owned())
}

fn read_file(path: &str) -> io::Result<String> {
    if !uri::is_absolute(path) {
        return Err(io::Error::other("save this file first"));
    }
    // Reading a device or a pipe might never end.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a file"));
    }
    fs::read_to_string(path)
}

/// Answers a request, unless its parameters make no sense.
fn reply<P: DeserializeOwned, T: Serialize>(
    request: Request,
    answer: impl FnOnce(P) -> T,
) -> Response {
    match serde_json::from_value(request.params) {
        Ok(params) => Response::new_ok(request.id, answer(params)),
        Err(error) => {
            let code = ErrorCode::InvalidParams as i32;
            Response::new_err(request.id, code, error.to_string())
        }
    }
}

const fn markdown(value: String) -> MarkupContent {
    MarkupContent {
        kind: MarkupKind::Markdown,
        value,
    }
}

/// The closest of the kinds that editors have an icon for.
const fn completion_kind(kind: ItemKind) -> CompletionItemKind {
    match kind {
        ItemKind::Field => CompletionItemKind::FIELD,
        ItemKind::Method => CompletionItemKind::METHOD,
        ItemKind::Function => CompletionItemKind::FUNCTION,
        ItemKind::Variable | ItemKind::Set => CompletionItemKind::VARIABLE,
        ItemKind::Constant | ItemKind::External => CompletionItemKind::CONSTANT,
        ItemKind::Rule => CompletionItemKind::CLASS,
        ItemKind::Extension => CompletionItemKind::MODULE,
        ItemKind::Keyword => CompletionItemKind::KEYWORD,
        _ => CompletionItemKind::VALUE,
    }
}

fn read<T: DeserializeOwned>(notification: Notification) -> Option<T> {
    let method = notification.method;
    serde_json::from_value(notification.params)
        .inspect_err(|error| log::warn!("ignored a bad `{method}`: {error}"))
        .ok()
}

fn json(value: &impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).expect("the types of the protocol are valid JSON")
}

#[cfg(test)]
mod tests;
