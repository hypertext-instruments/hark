//! Nothing an input contains may cause a panic, a hang or a stack overflow.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use hark::{Compiler, Cursor, Har, Limits};

/// A small generator, so that a failure can be repeated.
struct Random(u64);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 % limit as u64).unwrap()
    }

    /// Changes a few places in `text`, using pieces of the text itself.
    fn mutate(&mut self, text: &str) -> String {
        let mut text: Vec<char> = text.chars().collect();
        for _ in 0..=self.below(2) {
            let at = self.below(text.len());
            let end = (at + self.below(12)).min(text.len());
            match self.below(4) {
                0 => drop(text.drain(at..end)),
                1 => {
                    let piece = text[at..end].to_vec();
                    let to = self.below(text.len());
                    text.splice(to..to, piece);
                }
                2 => text[at] = char::from(u8::try_from(32 + self.below(95)).unwrap()),
                _ => {
                    let junk = ["-1", "null", "\"\"", "é", "0", "(", "{}", "\\", "..", "[]"];
                    let junk = junk[self.below(junk.len())];
                    text.splice(at..end, junk.chars());
                }
            }
            if text.is_empty() {
                text.push(' ');
            }
        }
        text.into_iter().collect()
    }
}

/// Asks about a place as an editor would, and returns whether there was an answer.
fn ask(text: &str, offset: usize) -> bool {
    let file = "t.hark";
    let cursor = Cursor { file, offset };
    let load = |_: &str| Err(ErrorKind::NotFound.into());
    let compiler = Compiler::new();
    let completions = compiler.complete_with(file, text, cursor, load);
    let description = compiler.describe_with(file, text, cursor, load);
    for range in [
        completions.as_ref().map(|found| &found.range),
        description.as_ref().map(|found| &found.range),
    ]
    .into_iter()
    .flatten()
    {
        assert!(range.start <= offset && offset <= range.end);
        assert!(text.get(range.clone()).is_some());
    }
    completions.is_some() || description.is_some()
}

fn read(path: &str) -> String {
    fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join(path),
    )
    .unwrap()
}

#[test]
fn mutated_rules_and_files() {
    let limits = Limits {
        steps: 20_000,
        ..Limits::default()
    };
    let mut random = Random(0x5eed);
    let (mut compiled, mut loaded, mut answered) = (0, 0, 0);
    for case in [
        "level1/operators",
        "level1/undefined",
        "level1/modifiers",
        "level1/targets",
        "level1/bodies",
        "level2/evidence",
        "level2/scopes",
        "level2/example_rules",
    ] {
        let rules = read(&format!("conformance/{case}/rule.hark"));
        let har = read(&format!("conformance/{case}/input.har"));
        let original = Compiler::new().compile_str("rule.hark", &rules).unwrap();
        for _ in 0..250 {
            if let Ok(har) = Har::load(random.mutate(&har).as_bytes(), limits) {
                loaded += 1;
                let _ = original.scanner().limits(limits).scan(&har);
            }
            let mutated = random.mutate(&rules);
            let offset = random.below(mutated.len() + 2);
            answered += usize::from(ask(&mutated, offset));
            if let Some(typed) = mutated.get(..offset) {
                answered += usize::from(ask(typed, offset));
            }
            match Compiler::new().compile_str("rule.hark", &mutated) {
                Ok(mutated) => {
                    compiled += 1;
                    let har = Har::load(har.as_bytes(), limits).unwrap();
                    let _ = mutated.scanner().limits(limits).scan(&har);
                }
                // Showing an error reads the source at its position.
                Err(rejected) => assert!(!rejected.to_string().is_empty()),
            }
            if let Ok(formatted) = hark::format("rule.hark", &mutated) {
                let again = hark::format("rule.hark", &formatted).unwrap();
                assert_eq!(formatted, again, "formatting is not stable");
            }
        }
    }
    // The mutations are small enough that a good share are still valid.
    assert!(
        compiled > 100 && loaded > 100 && answered > 1000,
        "{compiled} compiled, {loaded} loaded, {answered} answered"
    );
}

/// The deepest expressions that parse, run on a thread with the default stack.
#[test]
fn deep_expressions() {
    let har = Har::load(br#"{"log": {"entries": [{}]}}"#, Limits::default()).unwrap();
    let limits = Limits {
        loop_nesting: 100,
        ..Limits::default()
    };
    for (open, inner, close) in [
        ("(true and ", "true", ")"),
        ("not ", "true", ""),
        ("for any i in [1] : (", "true", ")"),
        ("count([1 for i in [1] where ", "true", "]) > 0"),
        ("with a = 1 : (", "true", ")"),
        ("lower(\"a\" + ", "\"b\"", ") == \"ab\""),
    ] {
        for depth in [10, 30, 62] {
            // Some of these do not type-check when nested. What matters is that they return.
            let condition = format!("{}{inner}{}", open.repeat(depth), close.repeat(depth));
            let rules = format!("rule r {{ condition: {condition} }}");
            let innermost = rules.rfind(inner).unwrap();
            ask(&rules, innermost);
            ask(&rules[..innermost], innermost);
            if let Ok(rules) = Compiler::new().compile_str("t.hark", &rules) {
                let _ = rules.scanner().limits(limits).scan(&har);
            }
        }
    }
}

#[test]
fn deep_files() {
    let limits = Limits {
        json_nesting: usize::MAX,
        ..Limits::default()
    };
    let deep = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    let har = |depth: usize| format!(r#"{{"log": {{"entries": [{{"_x": {}}}]}}}}"#, deep(depth));
    let rules = Compiler::new()
        .compile_str(
            "t.hark",
            "rule r { condition: _x == _x and count(distinct([_x])) == 1 }",
        )
        .unwrap();
    let loaded = Har::load(har(500).as_bytes(), limits).unwrap();
    assert_eq!(rules.scanner().scan(&loaded).matches.len(), 1);
    assert!(Har::load(har(1_000_000).as_bytes(), limits).is_err());
}
