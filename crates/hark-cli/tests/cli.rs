//! The `hark` command as a user runs it.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const HAR: &str = r#"{"log": {"entries": [
    {"request": {"url": "https://a.example/?k=secret"}, "response": {"status": 200}},
    {"response": {"content": {"text": "%", "encoding": "base64"}}}
]}}"#;

struct Output {
    success: bool,
    stdout: String,
    stderr: String,
}

fn hark(args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_hark"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // It may exit without reading all of this.
    let _ = child.stdin.take().unwrap().write_all(stdin.as_bytes());
    let output = child.wait_with_output().unwrap();
    Output {
        success: output.status.success(),
        stdout: String::from_utf8(output.stdout).unwrap(),
        stderr: String::from_utf8(output.stderr).unwrap(),
    }
}

fn write(name: &str, text: &str) -> String {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    fs::write(&path, text).unwrap();
    path.display().to_string()
}

const RULES: &str = r#"external list HOSTS = []
external number LEAST = 0
rule r : t {
  patterns:
    $a = "secret"
  condition:
    $a and request.url.host in HOSTS and response.status >= LEAST
}
"#;

#[test]
fn scan_writes_one_object_per_match() {
    let rules = write("scan.hark", RULES);
    let har = write("scan.har", HAR);
    let output = hark(&["scan", &rules, &har], "");
    assert!(
        output.success && output.stdout.is_empty(),
        "{}",
        output.stderr
    );
    assert!(
        output
            .stderr
            .contains("entry 1: response body is not valid Base64")
    );

    let define = ["-d", "HOSTS=b.example, a.example", "-d", "LEAST=200"];
    let output = hark(&[&["scan", &rules, "-"], &define[..]].concat(), HAR);
    assert_eq!(
        output.stdout,
        concat!(
            r#"{"rule":"r","scope":"entry","tags":["t"],"meta":{},"entries":[0],"matches":["#,
            r#"{"pattern":"$a","entry":0,"target":"request.url","offset":21,"length":6,"#,
            r#""text":"secret"}]}"#,
            "\n"
        )
    );

    let args = [&["scan", "--redact-all", &rules, &har, &har], &define[..]].concat();
    let output = hark(&args, "");
    assert_eq!(output.stdout.lines().count(), 2);
    assert!(output.stdout.starts_with(r#"{"file":""#));
    assert!(output.stdout.contains("sha256:2bb80d537b1da3e3"));
}

#[test]
fn problems_are_reported_and_fail() {
    let rules = write("problems.hark", RULES);
    let har = write("problems.har", HAR);
    let broken = write("broken.har", "{}");
    for (args, want) in [
        (vec!["scan", &rules, &broken], "`log.entries` is missing"),
        (vec!["scan", &rules, "missing.har"], "missing.har"),
        (vec!["scan", &rules, &rules], "expected value"),
        (
            vec!["scan", "missing.hark", &har],
            "cannot read missing.hark",
        ),
        (
            vec!["scan", &rules, &har, "-d", "NOPE=1"],
            "no external value `NOPE`",
        ),
        (
            vec!["scan", &rules, &har, "-d", "LEAST=x"],
            "bad value for `LEAST`",
        ),
        (
            vec!["scan", &rules, &har, "-d", "LEAST"],
            "is not NAME=VALUE",
        ),
        (
            vec!["scan", &rules, &har, "--max-steps", "2"],
            "more steps than the limit",
        ),
    ] {
        let output = hark(&args, "");
        assert!(!output.success, "{args:?}");
        assert_eq!(
            output.stderr.matches(want).count(),
            1,
            "{args:?}: {}",
            output.stderr
        );
    }
}

#[test]
fn check_reports_errors_and_warnings() {
    let warning = write(
        "warning.hark",
        "rule r { patterns: $a = \"a\" condition: true }",
    );
    let output = hark(&["check", &warning], "");
    assert!(output.success);
    assert!(
        output
            .stderr
            .contains("warning.hark:1:20: warning: pattern `$a` is not used")
    );
    let error = write("error.hark", "rule r { condition: tru }");
    let output = hark(&["check", &warning, &error], "");
    assert!(!output.success);
    assert!(
        output
            .stderr
            .contains("error.hark:1:21: error: unknown name `tru`")
    );
}

#[test]
fn fmt_formats_in_place() {
    let messy = "rule r{\ncondition:\ntrue\n}";
    let neat = "rule r {\n  condition:\n    true\n}\n";
    let path = write("fmt.hark", messy);
    assert!(!hark(&["fmt", "--check", &path], "").success);
    assert_eq!(fs::read_to_string(&path).unwrap(), messy);
    assert!(hark(&["fmt", &path], "").success);
    assert_eq!(fs::read_to_string(&path).unwrap(), neat);
    assert!(hark(&["fmt", "--check", &path], "").success);
    assert_eq!(hark(&["fmt", "-"], messy).stdout, neat);
    assert!(!hark(&["fmt", "-"], "rule").success);
}

#[test]
fn color_is_only_for_terminals_or_on_request() {
    let rules = write("color.hark", "rule r { condition: nope }");
    let escape = '\x1b';
    // These tests read a pipe, not a terminal.
    assert!(!hark(&["check", &rules], "").stderr.contains(escape));
    let colored = hark(&["check", &rules, "--color", "always"], "").stderr;
    assert!(colored.contains("\x1b[1;31merror\x1b[0m"), "{colored}");
    assert!(
        !hark(&["--color=never", "check", &rules], "")
            .stderr
            .contains(escape)
    );
    let missing = hark(&["check", "missing.hark", "--color=always"], "").stderr;
    assert!(missing.starts_with("\x1b[1;31merror\x1b[0m: "), "{missing}");

    let rules = write("color_match.hark", RULES);
    let args = [
        "scan",
        "--color=always",
        &rules,
        "-",
        "-d",
        "HOSTS=a.example",
    ];
    let output = hark(&args, HAR);
    assert!(!output.stdout.is_empty() && !output.stdout.contains(escape));
    assert!(output.stderr.contains("\x1b[1;33mwarning\x1b[0m: "));
}

#[test]
fn the_version_names_the_command() {
    assert!(hark(&["--version"], "").stdout.starts_with("hark 0."));
}

#[test]
fn the_example_rules_are_formatted() {
    let rules = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../rules/examples.hark");
    let output = hark(&["fmt", "--check", &rules.display().to_string()], "");
    assert!(output.success, "{}", output.stderr);
}

#[test]
fn lsp_serves_an_editor() {
    let messages = [
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"capabilities":{}}}"#,
        r#"{"jsonrpc":"2.0","method":"initialized","params":{}}"#,
        r#"{"jsonrpc":"2.0","method":"textDocument/didOpen","params":{"textDocument":{"uri":"file:///a.hark","languageId":"hark","version":1,"text":"rule a { condition: tme > 1s }"}}}"#,
    ];
    let end = [
        r#"{"jsonrpc":"2.0","id":2,"method":"shutdown"}"#,
        r#"{"jsonrpc":"2.0","method":"exit"}"#,
    ];
    let frame = |text: &&str| format!("Content-Length: {}\r\n\r\n{text}", text.len());
    let start: String = messages.iter().map(frame).collect();
    let session: String = messages.iter().chain(&end).map(frame).collect();

    let output = hark(&["lsp"], &session);
    assert!(output.success, "{}", output.stderr);
    assert!(
        output
            .stdout
            .contains(r#""documentFormattingProvider":true"#)
    );

    // An editor that goes away without a word is an error, but not before the results.
    let output = hark(&["lsp"], &start);
    assert!(!output.success);
    assert!(output.stdout.contains("unknown name `tme`"));
    assert!(output.stderr.starts_with("error: "), "{}", output.stderr);
}
