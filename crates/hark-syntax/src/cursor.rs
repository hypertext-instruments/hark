//! The word at a cursor, for editors.

use std::ops::Range;

use crate::lexer::ends_in_code;

/// The name or pattern that a cursor is in or next to, with its sigil. It is empty between
/// words, where a new one could start.
///
/// Returns `None` where no name can be: in a string, a regular expression, a comment or a
/// number.
#[must_use]
pub fn word_at(src: &str, cursor: usize) -> Option<Range<usize>> {
    let (before, after) = src.split_at_checked(cursor)?;
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut start = before.trim_end_matches(is_part).len();
    let mut end = src.len() - after.trim_start_matches(is_part).len();
    if src[start..end].starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    let is_sigil = |c: char| matches!(c, '$' | '#' | '@' | '!');
    if before[..start].ends_with(is_sigil) {
        start -= 1;
    } else if start == end && after.starts_with(is_sigil) && !after.starts_with("!=") {
        end += 1;
        end = src.len() - src[end..].trim_start_matches(is_part).len();
    }
    ends_in_code(&src[..start]).then_some(start..end)
}

#[cfg(test)]
mod tests {
    use super::word_at;

    /// The word at the `|`, or `-` if there can be none.
    fn word(src: &str) -> String {
        let cursor = src.find('|').unwrap();
        let src = src.replace('|', "");
        word_at(&src, cursor).map_or("-".to_owned(), |range| src[range].to_owned())
    }

    #[test]
    fn words_include_what_is_on_both_sides() {
        for (src, expected) in [
            ("a re|quest.url", "request"),
            ("request.|", ""),
            ("request.|url", "url"),
            ("request|.url", "request"),
            ("a |", ""),
            ("not $a|", "$a"),
            ("not |$ab c", "$ab"),
            ("not $|", "$"),
            ("#a|b > 1", "#ab"),
            ("a |!= b", ""),
            ("(0..|", ""),
        ] {
            assert_eq!(word(src), expected, "{src}");
        }
    }

    #[test]
    fn text_and_numbers_have_no_words() {
        for src in ["\"a|b\"", "/a|b/", "// a|", "/* a| */", "10|s", "time > 2|"] {
            assert_eq!(word(src), "-", "{src}");
        }
    }
}
