//! The built-in functions.
//!
//! Each takes arguments that are already evaluated, and returns [`Value::Undefined`] for
//! one it cannot use. The functions here only compute; those that need a limit or a cache
//! are in `eval`.

pub(crate) mod convert;
pub(crate) mod extract;
pub(crate) mod measure;
pub(crate) mod test;

/// Lower-case hexadecimal digits.
pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Shorthand for evaluating a condition on an empty entry.
#[cfg(test)]
pub(crate) fn holds(condition: &str) -> Option<bool> {
    use hark_har::{Har, LoadOptions};

    // A rule can only say whether it matched, so `undefined` takes two rules to see.
    let rules =
        format!("rule yes {{ condition: {condition} }} rule no {{ condition: not ({condition}) }}");
    let program = hark_compiler::Compiler::new()
        .compile_str("t.hark", &rules)
        .unwrap_or_else(|rejected| panic!("{rejected}"))
        .program;
    let har = Har::from_slice(br#"{"log": {"entries": [{}]}}"#, LoadOptions::default()).unwrap();
    let report = crate::Scanner::new(&program).unwrap().scan(&har);
    assert_eq!(report.errors, []);
    report.matches.first().map(|found| found.rule == "yes")
}

#[cfg(test)]
#[track_caller]
pub(crate) fn assert_holds(conditions: &[&str]) {
    for condition in conditions {
        assert_eq!(holds(condition), Some(true), "{condition}");
    }
}

#[cfg(test)]
#[track_caller]
pub(crate) fn assert_undefined(expressions: &[&str]) {
    for expression in expressions {
        assert_eq!(
            holds(&format!("defined ({expression})")),
            Some(false),
            "{expression}"
        );
    }
}
