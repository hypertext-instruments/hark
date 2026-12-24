//! What the words of the language mean, for editors.

/// What a reserved word means, in Markdown. `None` for one that says it all by itself.
#[must_use]
pub fn describe(word: &str) -> Option<&'static str> {
    let entry = WORDS.iter().find(|(known, _)| *known == word)?;
    Some(entry.1)
}

const WORDS: &[(&str, &str)] = &[
    // File level.
    ("rule", "A rule: some patterns, and a condition over them."),
    (
        "private",
        "Keeps a rule, or the matches of a pattern, out of the report.",
    ),
    (
        "global",
        "The other rules with the same scope apply only where this rule matches.",
    ),
    (
        "include",
        "Inserts another rule file, found relative to this one.",
    ),
    ("import", "Loads an extension of the host."),
    ("const", "Names a value or a regular expression."),
    (
        "external",
        "A value that the host supplies, with an optional default.",
    ),
    // Sections.
    ("meta", "Facts about the rule, copied to the report."),
    (
        "scope",
        "What the condition is about: `entry`, which is the default, `page` or `log`.",
    ),
    (
        "patterns",
        "The text, regular expressions and bytes to search for.",
    ),
    (
        "select",
        "Named sets of entries, for rules with `scope: page` or `scope: log`.",
    ),
    (
        "condition",
        "The expression that decides whether the rule matches.",
    ),
    // Modifiers.
    ("nocase", "Ignores ASCII case."),
    (
        "fullword",
        "No ASCII letter or digit directly before or after.",
    ),
    ("wide", "Matches the text as UTF-16LE."),
    ("ascii", "With `wide`, also matches the plain form."),
    (
        "xor",
        "Matches the text XORed with one byte: any, or one of a range as in `xor(0x01-0x1f)`.",
    ),
    ("base64", "Matches the text inside Base64 data."),
    ("base64url", "Matches the text inside URL-safe Base64 data."),
    (
        "urlenc",
        "Lets any byte of the text appear either literally or as `%XX`.",
    ),
    (
        "hexenc",
        "Matches the text written as hex digits, in either case.",
    ),
    ("redact", "Reports a hash instead of the matched text."),
    // Operators.
    ("and", "True if both sides are."),
    ("or", "True if either side is."),
    (
        "not",
        "True if what follows is false. Test a flag that may be missing with `not (x ?? false)`.",
    ),
    ("defined", "Whether what follows has a value."),
    (
        "in",
        "Whether a value is in a list or a range. After a pattern, the place to search.",
    ),
    (
        "at",
        "Where a match has to start: an offset, or a range of them.",
    ),
    (
        "matches",
        "Whether a regular expression matches anywhere in a string. Anchor it with `^` and `$`.",
    ),
    ("contains", "Whether the right side occurs in the left."),
    ("icontains", "Like `contains`, ignoring ASCII case."),
    ("startswith", "Whether the left side begins with the right."),
    ("istartswith", "Like `startswith`, ignoring ASCII case."),
    (
        "endswith",
        "Whether the left side ends with the right. Test a domain with `in_domain()` instead.",
    ),
    ("iendswith", "Like `endswith`, ignoring ASCII case."),
    (
        "iequals",
        "Whether two strings are equal, ignoring ASCII case.",
    ),
    (
        "within",
        "Limits the time from the start of the first entry to the start of the last.",
    ),
    // Loops and sets.
    (
        "for",
        "Tests each item: `for any x in list : ( ... )`. Or builds a list: `[x.name for x in list]`.",
    ),
    ("any", "At least one."),
    (
        "all",
        "Every one. False if there are none, unlike in standard logic.",
    ),
    ("none", "Not one. True if there are none."),
    (
        "of",
        "The patterns to test: `them`, or a list such as `($a, $b*)`.",
    ),
    ("them", "Every pattern of the rule."),
    (
        "where",
        "The test that an item has to pass to be in the list.",
    ),
    ("with", "Gives a value a name: `with t = jwt(x) : ( ... )`."),
];

#[cfg(test)]
mod tests {
    use super::WORDS;
    use crate::lexer::is_reserved;

    #[test]
    fn only_reserved_words_are_described() {
        for (word, text) in WORDS {
            assert!(is_reserved(word), "{word}");
            assert!(text.ends_with('.'), "{word}");
        }
    }
}
