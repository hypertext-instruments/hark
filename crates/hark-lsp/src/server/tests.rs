//! Drives the server the way an editor does.

use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::*;

/// An editor connected to a server.
struct Editor {
    connection: Connection,
    server: thread::JoinHandle<Result<(), Error>>,
    requests: i32,
}

impl Editor {
    fn start(capabilities: &Value) -> (Self, Value) {
        let (connection, theirs) = Connection::memory();
        let server = thread::spawn(move || serve(&theirs, &Compiler::new()));
        let mut editor = Self {
            connection,
            server,
            requests: 0,
        };
        let result = editor.ask("initialize", json!({ "capabilities": capabilities }));
        editor.tell("initialized", json!({}));
        (editor, result.unwrap())
    }

    fn new() -> Self {
        Self::start(&json!({})).0
    }

    fn tell(&self, method: &str, params: Value) {
        let notification = Notification::new(method.to_owned(), params);
        self.connection.sender.send(notification.into()).unwrap();
    }

    fn receive(&self) -> Message {
        let timeout = Duration::from_secs(20);
        self.connection.receiver.recv_timeout(timeout).unwrap()
    }

    /// Sends a request and returns its result, or its error code.
    fn ask(&mut self, method: &str, params: Value) -> Result<Value, i32> {
        self.requests += 1;
        let id = RequestId::from(self.requests);
        let request = Request::new(id.clone(), method.to_owned(), params);
        self.connection.sender.send(request.into()).unwrap();
        loop {
            if let Message::Response(response) = self.receive() {
                assert_eq!(response.id, id);
                return response.response_result.map_err(|error| error.code);
            }
        }
    }

    fn open(&self, uri: &str, text: &str) {
        let document = json!({ "uri": uri, "languageId": "hark", "version": 1, "text": text });
        self.tell("textDocument/didOpen", json!({ "textDocument": document }));
    }

    fn change(&self, uri: &str, version: i32, text: &str) {
        self.tell(
            "textDocument/didChange",
            json!({
                "textDocument": { "uri": uri, "version": version },
                "contentChanges": [{ "text": text }],
            }),
        );
    }

    fn close(&self, uri: &str) {
        self.tell(
            "textDocument/didClose",
            json!({ "textDocument": { "uri": uri } }),
        );
    }

    /// Everything shown next for `uri`, as `line:column severity message`.
    fn problems(&self, uri: &str) -> Vec<String> {
        loop {
            let Message::Notification(notification) = self.receive() else {
                continue;
            };
            let params = notification.params;
            if notification.method != PublishDiagnostics::METHOD || params["uri"] != uri {
                continue;
            }
            let problem = |problem: &Value| {
                let start = &problem["range"]["start"];
                let kind = if problem["severity"] == 1 {
                    "error"
                } else {
                    "warning"
                };
                let message = problem["message"].as_str().unwrap();
                format!("{}:{} {kind} {message}", start["line"], start["character"])
            };
            let problems = params["diagnostics"].as_array().unwrap();
            return problems.iter().map(problem).collect();
        }
    }

    fn format(&mut self, uri: &str) -> Value {
        let options = json!({ "tabSize": 2, "insertSpaces": true });
        let params = json!({ "textDocument": { "uri": uri }, "options": options });
        self.ask("textDocument/formatting", params).unwrap()
    }

    /// Asks about the end of `before`, the text up to the cursor.
    fn ask_at(&mut self, method: &str, uri: &str, before: &str) -> Value {
        let line = before.matches('\n').count();
        let column = before.lines().next_back().unwrap_or_default();
        let column = column.encode_utf16().count();
        let position = json!({ "line": line, "character": column });
        let params = json!({ "textDocument": { "uri": uri }, "position": position });
        self.ask(method, params).unwrap()
    }

    fn labels(&mut self, uri: &str, before: &str) -> Vec<String> {
        let items = self.ask_at("textDocument/completion", uri, before);
        let items = items.as_array().cloned().unwrap_or_default();
        let label = |item: &Value| item["label"].as_str().unwrap().to_owned();
        items.iter().map(label).collect()
    }

    fn stop(mut self) {
        self.ask("shutdown", Value::Null).unwrap();
        self.tell("exit", Value::Null);
        self.server.join().unwrap().unwrap();
    }
}

/// A folder of files that is removed afterwards.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let path = std::env::temp_dir().join(format!("hark lsp {name} {}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        let folder = Self(path);
        for (name, text) in files {
            fs::write(folder.0.join(name), text).unwrap();
        }
        folder
    }

    fn uri(&self, name: &str) -> String {
        let path = Path::new(&self.0).join(name);
        let path = path.to_str().unwrap().replace('\\', "/");
        uri::from_path(&path).unwrap().as_str().to_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const FILE: &str = "file:///rules/a.hark";

#[test]
fn problems_follow_the_text() {
    let editor = Editor::new();
    editor.open(FILE, "rule a {\n  condition: \"😀\" == tme\n}");
    let problems = editor.problems(FILE);
    assert_eq!(problems.len(), 1);
    assert!(
        problems[0].starts_with("1:21 error unknown name `tme`"),
        "{problems:?}"
    );

    editor.change(
        FILE,
        2,
        "rule a {\n  patterns: $a = \"x\"\n  condition: true\n}",
    );
    let problems = editor.problems(FILE);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].starts_with("1:12 warning"), "{problems:?}");

    editor.change(FILE, 3, "rule a { condition: true }");
    assert_eq!(editor.problems(FILE), [""; 0]);
    editor.stop();
}

#[test]
fn columns_are_in_the_encoding_that_the_editor_offers() {
    let general = json!({ "general": { "positionEncodings": ["utf-16", "utf-8"] } });
    let (editor, result) = Editor::start(&general);
    assert_eq!(result["capabilities"]["positionEncoding"], "utf-8");
    editor.open(FILE, "rule a {\n  condition: \"😀\" == tme\n}");
    assert!(editor.problems(FILE)[0].starts_with("1:23 "));
    editor.stop();
}

#[test]
fn closing_a_file_clears_it() {
    let editor = Editor::new();
    editor.open(FILE, "rule");
    assert_eq!(editor.problems(FILE).len(), 1);
    editor.close(FILE);
    assert_eq!(editor.problems(FILE), [""; 0]);
    editor.stop();
}

#[test]
fn an_included_file_is_the_one_in_the_editor() {
    let main = "const LIMIT = 1\ninclude \"part.hark\"\nrule a { condition: b }";
    let part = "rule b { condition: time > LIMIT }";
    let folder = Folder::new("include", &[("part.hark", "rule c { condition: nope }")]);
    let [main_uri, part_uri] = ["main.hark", "part.hark"].map(|name| folder.uri(name));
    let editor = Editor::new();

    // On disk, the part has a problem and does not define `b`.
    editor.open(&main_uri, main);
    assert_eq!(editor.problems(&main_uri).len(), 1);
    assert_eq!(editor.problems(&part_uri).len(), 1);

    // In the editor it has none. It is no problem that `LIMIT` is from the other file.
    editor.open(&part_uri, part);
    assert_eq!(editor.problems(&main_uri), [""; 0]);
    assert_eq!(editor.problems(&part_uri), [""; 0]);

    // On its own it does have one.
    editor.close(&main_uri);
    assert_eq!(editor.problems(&main_uri), [""; 0]);
    assert!(editor.problems(&part_uri)[0].contains("unknown name `LIMIT`"));
    editor.stop();
}

#[test]
fn a_change_on_disk_is_noticed() {
    let folder = Folder::new("disk", &[]);
    let uri = folder.uri("main.hark");
    let watching = json!({ "didChangeWatchedFiles": { "dynamicRegistration": true } });
    let (editor, _) = Editor::start(&json!({ "workspace": watching }));
    let Message::Request(request) = editor.receive() else {
        panic!("expected a request to watch files");
    };
    assert_eq!(request.method, "client/registerCapability");
    let response = Response::new_ok(request.id, ());
    editor.connection.sender.send(response.into()).unwrap();

    editor.open(&uri, "include \"part.hark\"\nrule a { condition: b }");
    assert_eq!(editor.problems(&uri).len(), 2);
    fs::write(folder.0.join("part.hark"), "rule b { condition: true }").unwrap();
    let change = json!({ "uri": folder.uri("part.hark"), "type": 1 });
    editor.tell(
        "workspace/didChangeWatchedFiles",
        json!({ "changes": [change] }),
    );
    assert_eq!(editor.problems(&uri), [""; 0]);
    editor.stop();
}

#[test]
fn files_that_include_each_other_are_checked_once() {
    let folder = Folder::new("cycle", &[]);
    let [a, b] = ["a.hark", "b.hark"].map(|name| folder.uri(name));
    let editor = Editor::new();
    editor.open(&a, "include \"b.hark\"\nrule a { condition: b }");
    editor.problems(&a);
    editor.open(&b, "include \"a.hark\"\nrule b { condition: nope }");
    assert_eq!(editor.problems(&a), [""; 0]);
    assert_eq!(editor.problems(&b).len(), 1);
    editor.stop();
}

#[test]
fn a_new_file_cannot_include_until_it_is_saved() {
    let editor = Editor::new();
    let uri = "untitled:Untitled-1";
    editor.open(uri, "include \"part.hark\"\nrule a { condition: true }");
    let problems = editor.problems(uri);
    assert_eq!(problems.len(), 1);
    assert!(problems[0].contains("save this file first"), "{problems:?}");
    editor.stop();
}

#[test]
fn an_include_of_something_other_than_a_file_is_refused() {
    let folder = Folder::new("folder", &[]);
    let uri = folder.uri("main.hark");
    let editor = Editor::new();
    editor.open(&uri, "include \".\"");
    assert!(editor.problems(&uri)[0].contains("not a file"));
    editor.stop();
}

#[test]
fn formatting_edits_only_what_differs() {
    let mut editor = Editor::new();
    editor.open(FILE, "rule a {\n  condition:\n  time>1s\n}\n");
    let edits = json!([{
        "range": {
            "start": { "line": 2, "character": 0 },
            "end": { "line": 3, "character": 0 },
        },
        "newText": "    time > 1s\n",
    }]);
    assert_eq!(editor.format(FILE), edits);

    editor.change(FILE, 2, "rule a {\n  condition:\n    time > 1s\n}\n");
    assert_eq!(editor.format(FILE), json!([]));

    // It has a syntax error, so it stays as it is.
    editor.change(FILE, 3, "rule a {\ncondition:\n}\n");
    assert_eq!(editor.format(FILE), Value::Null);
    assert_eq!(editor.format("file:///rules/not-open.hark"), Value::Null);
    editor.stop();
}

#[test]
fn completion_offers_what_fits() {
    let mut editor = Editor::new();
    let before = "rule a {\n  condition: \"😀\" == request.url.ho";
    editor.open(FILE, &format!("{before}x and\n}}"));
    let items = editor.ask_at("textDocument/completion", FILE, before);
    let host = json!({
        "label": "host",
        "kind": 5,
        "detail": "string",
        "documentation": {
            "kind": "markdown",
            "value": "The host, in lower case and without a trailing dot.",
        },
        "sortText": "0002",
        "textEdit": {
            "range": {
                "start": { "line": 1, "character": 33 },
                "end": { "line": 1, "character": 36 },
            },
            "newText": "host",
        },
    });
    assert_eq!(items[2], host);
    assert_eq!(editor.labels("file:///rules/not-open.hark", ""), [""; 0]);
    assert_eq!(editor.labels(FILE, "rule "), [""; 0]);
    editor.stop();
}

#[test]
fn hover_tells_what_a_name_is() {
    let mut editor = Editor::new();
    let text = "const LIMIT = 5\nrule a { condition: time > LIMIT }";
    editor.open(FILE, text);
    let hover = editor.ask_at("textDocument/hover", FILE, &text[..text.len() - 3]);
    assert_eq!(hover["contents"]["value"], "```hark\nconst LIMIT = 5\n```");
    let start = json!({ "line": 1, "character": 27 });
    assert_eq!(hover["range"]["start"], start);
    let hover = editor.ask_at(
        "textDocument/hover",
        FILE,
        "const LIMIT = 5\nrule a { condition: ti",
    );
    let expected = "```hark\ntime: number\n```\n\nTotal elapsed time in milliseconds.";
    assert_eq!(hover["contents"]["value"], expected);
    let nothing = editor.ask_at("textDocument/hover", FILE, "const LIMIT =");
    assert_eq!(nothing, Value::Null);
    editor.stop();
}

#[test]
fn a_part_of_an_open_file_knows_its_names() {
    let folder = Folder::new("part", &[]);
    let [main, part] = ["main.hark", "part.hark"].map(|name| folder.uri(name));
    let mut editor = Editor::new();
    let text = "rule a { condition: time > ";
    editor.open(&part, text);
    editor.problems(&part);
    assert!(!editor.labels(&part, text).contains(&"LIMIT".to_owned()));
    editor.open(&main, "const LIMIT = 1\ninclude \"part.hark\"");
    editor.problems(&main);
    assert!(editor.labels(&part, text).contains(&"LIMIT".to_owned()));
    // It still answers if the other file no longer includes it, but has not been checked.
    editor.change(&main, 2, "const LIMIT = 1");
    assert!(editor.labels(&part, text).contains(&"time".to_owned()));
    editor.stop();
}

#[test]
fn unknown_and_bad_messages_do_not_stop_it() {
    let mut editor = Editor::new();
    let rename = editor.ask("textDocument/rename", json!({}));
    assert_eq!(rename, Err(ErrorCode::MethodNotFound as i32));
    let hover = editor.ask("textDocument/hover", json!({}));
    assert_eq!(hover, Err(ErrorCode::InvalidParams as i32));
    let format = editor.ask("textDocument/formatting", json!({ "options": 1 }));
    assert_eq!(format, Err(ErrorCode::InvalidParams as i32));
    editor.tell("$/setTrace", json!({ "value": "off" }));
    editor.tell("textDocument/didOpen", json!([]));
    editor.change("file:///rules/not-open.hark", 1, "rule");
    editor.open(FILE, "rule");
    assert_eq!(editor.problems(FILE).len(), 1);
    editor.stop();
}

#[test]
fn an_editor_that_vanishes_is_an_error() {
    let editor = Editor::new();
    drop(editor.connection);
    assert!(editor.server.join().unwrap().is_err());
}
