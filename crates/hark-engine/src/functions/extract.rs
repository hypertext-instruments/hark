//! Functions that find values inside text. `jsonpath()` is in `eval`, because it needs the
//! step limit.

use regex::bytes::Regex;

use crate::value::Value;

/// A capture group of the first match.
pub(crate) fn extract(text: &[u8], regex: &Regex, group: usize) -> Value {
    regex
        .captures(text)
        .and_then(|groups| groups.get(group).map(|group| group.as_bytes().to_vec()))
        .into()
}

#[cfg(test)]
mod tests {
    use crate::functions::{assert_holds, assert_undefined};

    #[test]
    fn groups_are_extracted() {
        assert_holds(&[
            r#"extract("id=42; id=43", /id=(\d+)/, 1) == "42""#,
            r#"extract("id=42", /id=(\d+)/, 0) == "id=42""#,
            r#"extract("a", /a(b?)/, 1) == """#,
        ]);
        assert_undefined(&[
            r#"extract("a", /b/, 0)"#,
            r#"extract("a", /a/, 1)"#,
            r#"extract("a", /a/, -1)"#,
            r#"extract("a", /a|(b)/, 1)"#,
        ]);
    }

    #[test]
    fn json_paths_are_followed() {
        assert_holds(&[
            r#"jsonpath("{\"a\": {\"t\": 1}, \"t\": 2}", "$..t") == [2, 1]"#,
            r#"count(jsonpath("{}", "$..t")) == 0"#,
        ]);
        assert_undefined(&[r#"jsonpath("{", "$..t")"#, r#"jsonpath("{}", "t")"#]);
    }
}
