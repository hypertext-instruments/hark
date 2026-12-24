//! Reaching a limit is an error, never a silent "no match".

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use hark::{Compiler, Har, Limit, Limits, Report};

fn scan(rules: &str, har: &str, limits: Limits) -> Report {
    let rules = Compiler::new()
        .compile_str("t.hark", rules)
        .unwrap_or_else(|rejected| panic!("{rejected}"));
    let har = Har::load(har.as_bytes(), Limits::default()).unwrap();
    rules.scanner().limits(limits).scan(&har)
}

fn with_body(text: &str) -> String {
    let text = serde_json::Value::from(text);
    format!(r#"{{"log": {{"entries": [{{"response": {{"content": {{"text": {text}}}}}}}]}}}}"#)
}

/// The limits that a rule with this condition reached, on an entry with this body.
fn reached(condition: &str, body: &str, limits: Limits) -> Vec<Limit> {
    let rules = format!("rule r {{ patterns: $a = \"a\" condition: {condition} or $a and false }}");
    let report = scan(&rules, &with_body(body), limits);
    report.errors.iter().map(|error| error.limit).collect()
}

#[test]
fn body_size() {
    let limits = Limits {
        body_bytes: 3,
        ..Limits::default()
    };
    assert_eq!(reached("$a in response.body", "aaa", limits), []);
    assert_eq!(
        reached("$a in response.body", "aaaa", limits),
        [Limit::BodyBytes]
    );
    assert_eq!(
        reached("response.body contains \"a\"", "aaaa", limits),
        [Limit::BodyBytes]
    );
    // A rule that does not look at the body is not affected.
    assert_eq!(
        scan("rule r { condition: true }", &with_body("aaaa"), limits).errors,
        []
    );
}

#[test]
fn match_count() {
    let limits = Limits {
        matches: 3,
        ..Limits::default()
    };
    assert_eq!(reached("#a == 3", "aaa", limits), []);
    assert_eq!(reached("#a == 3", "aaaa", limits), [Limit::Matches]);
}

#[test]
fn steps() {
    let slow = "for all i in (1..1000) : (for all j in (1..1000) : (i > 0))";
    let limits = Limits {
        steps: 100_000,
        ..Limits::default()
    };
    assert_eq!(reached(slow, "", limits), [Limit::Steps]);
    assert_eq!(reached(slow, "", Limits::default()), []);
    // Neither a long range nor one that a computer could not count to is a problem.
    let endless = "for all i in (-9000000000000000000..9000000000000000000) : (true)";
    assert_eq!(reached(endless, "", Limits::default()), [Limit::Steps]);
    // Text that doubles in size at each step stops before memory runs out.
    let mut doubling = "\"aaaaaaaaaaaaaaaa\"".to_owned();
    for _ in 0..60 {
        doubling = format!("with x = {doubling} : (x + x)");
    }
    let doubling = format!("len({doubling}) > 1");
    assert_eq!(reached(&doubling, "", Limits::default()), [Limit::Steps]);
    let query = "count(jsonpath(response.body, \"$..*..*..*..*..*\")) > 1";
    let body = format!("{}{}", "[".repeat(100), "]".repeat(100));
    assert_eq!(reached(query, &body, Limits::default()), [Limit::Steps]);
}

#[test]
fn json_nesting() {
    let deep = |depth: usize| format!("{}{}", "[".repeat(depth), "]".repeat(depth));
    let limits = Limits::default();
    assert_eq!(
        reached("defined response.body.json", &deep(128), limits),
        []
    );
    let too_deep = [Limit::JsonNesting];
    assert_eq!(
        reached("defined response.body.json", &deep(129), limits),
        too_deep
    );
    assert_eq!(
        reached("defined json(response.body)", &deep(129), limits),
        too_deep
    );
}

#[test]
fn loop_nesting() {
    let limits = Limits {
        loop_nesting: 1,
        ..Limits::default()
    };
    assert_eq!(reached("for any i in (1..1) : (true)", "", limits), []);
    let nested = "for any i in (1..1) : (for any j in (1..1) : (true))";
    assert_eq!(reached(nested, "", limits), [Limit::LoopNesting]);
}

#[test]
fn errors_spread_to_rules_that_depend_on_them() {
    let limits = Limits {
        steps: 50,
        ..Limits::default()
    };
    let slow = "for all i in (1..1000) : (i > 0)";
    let rules = format!(
        "private rule slow {{ condition: {slow} }}
         rule uses {{ condition: not slow }}
         rule skips {{ condition: true or slow }}"
    );
    let report = scan(&rules, &with_body(""), limits);
    let names: Vec<_> = report
        .errors
        .iter()
        .map(|error| error.rule.as_str())
        .collect();
    assert_eq!(names, ["uses"]);
    assert_eq!(report.matches[0].rule, "skips");

    // A gate that cannot be decided stops the other rules, and says so.
    let rules = format!(
        "global private rule gate {{ condition: {slow} }}
         rule other {{ condition: true }}
         rule log_rule {{ scope: log condition: for any e in entries : (other(e)) }}"
    );
    let report = scan(&rules, &with_body(""), limits);
    let names: Vec<_> = report
        .errors
        .iter()
        .map(|error| error.rule.as_str())
        .collect();
    assert_eq!(names, ["gate", "log_rule"]);
    assert_eq!(report.matches, []);
}
