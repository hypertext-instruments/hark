//! Runs the cases in `conformance/`. See its README for the format.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::fs;
use std::path::{Path, PathBuf};

use hark::{Compiler, Diagnostic, Error, Har, Limits, SourceMap};

fn cases(group: &str) -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance");
    let entries = fs::read_dir(root.join(group)).unwrap();
    let mut cases: Vec<_> = entries.map(|entry| entry.unwrap().path()).collect();
    cases.sort();
    assert!(!cases.is_empty());
    cases
}

/// Runs every case of a group, so that one failure does not hide the others.
fn run(group: &str, check: impl Fn(&Path) -> Result<(), String>) {
    let failures: Vec<String> = cases(group)
        .iter()
        .filter_map(|case| {
            let failure = check(case).err()?;
            Some(format!("== {}\n{failure}", case.display()))
        })
        .collect();
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

/// The lines of two texts, side by side where they differ.
fn compare(expected: &[String], found: &[String]) -> Result<(), String> {
    if expected == found {
        return Ok(());
    }
    let mut out = String::new();
    for at in 0..expected.len().max(found.len()) {
        let line = |lines: &[String]| lines.get(at).cloned().unwrap_or_default();
        let (expected, found) = (line(expected), line(found));
        if expected != found {
            out.push_str(&format!("expected {expected}\n   found {found}\n"));
        }
    }
    Err(out)
}

fn matches(case: &Path) -> Result<(), String> {
    let rules = Compiler::new()
        .compile_file(case.join("rule.hark"))
        .map_err(|error| error.to_string())?;
    let har = fs::read(case.join("input.har")).unwrap();
    let har = Har::load(&har, Limits::default()).map_err(|error| error.to_string())?;
    let report = rules.scanner().scan(&har);
    if let Some(error) = report.errors.first() {
        return Err(error.to_string());
    }
    // Compared as text after parsing, so that the order of matches counts but the
    // formatting does not.
    let normalize = |line: &str| {
        let value: serde_json::Value = serde_json::from_str(line).unwrap();
        value.to_string()
    };
    let expected = fs::read_to_string(case.join("expected.jsonl")).unwrap();
    let expected: Vec<String> = expected.lines().map(normalize).collect();
    let found = report.matches.iter();
    let found: Vec<String> = found
        .map(|found| normalize(&serde_json::to_string(found).unwrap()))
        .collect();
    compare(&expected, &found)
}

fn diagnostics(case: &Path) -> Result<(), String> {
    let list = |diagnostics: &[Diagnostic], sources: &SourceMap| -> Vec<String> {
        diagnostics
            .iter()
            .map(|diagnostic| {
                let place = sources.locate(diagnostic.span);
                format!("{} {}:{}", diagnostic.severity, place.line, place.column)
            })
            .collect()
    };
    let found = match Compiler::new().compile_file(case.join("rule.hark")) {
        Ok(rules) => list(rules.warnings(), rules.sources()),
        Err(Error::Rejected(rejected)) => list(&rejected.diagnostics, &rejected.sources),
        Err(error) => return Err(error.to_string()),
    };
    let expected = fs::read_to_string(case.join("expected.txt")).unwrap();
    let expected: Vec<String> = expected.lines().map(str::to_owned).collect();
    compare(&expected, &found)
}

#[test]
fn level_1() {
    run("level1", matches);
}

#[test]
fn level_2() {
    run("level2", matches);
}

#[test]
fn errors() {
    run("errors", diagnostics);
}
