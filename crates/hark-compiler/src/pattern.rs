//! Turns pattern definitions into byte matchers.
//!
//! Every kind of pattern becomes one regular expression over bytes. The `regex` crate runs
//! in linear time, and searches for literal text as fast as a dedicated search would.

use std::ops::Range;

use hark_syntax::ast::{HexNode, Modifier, Pattern, PatternKind, Regex as RegexLit};
use hark_syntax::{Diagnostic, span::Span};
use regex::bytes::{Regex, RegexBuilder};
use regex_syntax::hir::{Class, Hir, HirKind};

/// The most memory one compiled pattern may take.
const SIZE_LIMIT: usize = 16 << 20;

/// The fewest bytes of text that can be found inside Base64 data.
const MIN_BASE64_LEN: usize = 3;

/// Finds one pattern in a buffer.
#[derive(Debug, Clone)]
pub struct Matcher {
    regex: Regex,
    fullword: Fullword,
}

#[derive(Debug, Clone)]
enum Fullword {
    /// Matches can be anywhere.
    No,

    /// Each match is checked after it is found. For text, a match that starts at a given
    /// place has only one possible end, so nothing is lost.
    Check {
        /// The UTF-16 form, if that is searched for.
        wide: Option<Vec<u8>>,

        /// The first byte of the text, if `xor` applies. The bytes around a
        /// match are decoded with the same key.
        xored: Option<u8>,
    },

    /// The expression includes the byte before and after, and the match is group 1. A
    /// check afterwards would miss a longer match that starts in the same place. `rest`
    /// is for searches that begin after the start of the buffer.
    Group { rest: Box<Regex> },
}

impl Matcher {
    /// The first match that starts at or after `from`. Matches are never empty.
    #[must_use]
    pub fn find_at(&self, haystack: &[u8], from: usize) -> Option<Range<usize>> {
        let mut at = from;
        while at <= haystack.len() {
            let found = match &self.fullword {
                Fullword::No | Fullword::Check { .. } => self.regex.find_at(haystack, at)?.range(),
                Fullword::Group { rest } => {
                    let groups = match at.checked_sub(1) {
                        // One byte back, so that the byte before `at` can be looked at.
                        Some(before) => rest.captures_at(haystack, before)?,
                        None => self.regex.captures(haystack)?,
                    };
                    groups.get(1)?.range()
                }
            };
            let accepted = match &self.fullword {
                Fullword::Check { wide, xored } => {
                    let key = match xored {
                        Some(first) => haystack.get(found.start).map_or(0, |b| b ^ first),
                        None => 0,
                    };
                    is_fullword(haystack, &found, wide.as_deref(), key)
                }
                Fullword::No | Fullword::Group { .. } => true,
            };
            if accepted && !found.is_empty() {
                return Some(found);
            }
            at = found.start + 1;
        }
        None
    }
}

fn is_fullword(haystack: &[u8], found: &Range<usize>, wide: Option<&[u8]>, key: u8) -> bool {
    let before = &haystack[..found.start];
    let after = &haystack[found.end..];
    if wide.is_some_and(|wide| haystack[found.clone()].eq_ignore_ascii_case(wide)) {
        let is_word = |unit: &[u8]| matches!(unit, [b, 0] if b.is_ascii_alphanumeric());
        !before.last_chunk::<2>().is_some_and(|unit| is_word(unit))
            && !after.first_chunk::<2>().is_some_and(|unit| is_word(unit))
    } else {
        let is_word = |b: &u8| (b ^ key).is_ascii_alphanumeric();
        !before.last().is_some_and(is_word) && !after.first().is_some_and(is_word)
    }
}

/// Compiles a regular expression literal.
///
/// # Errors
///
/// Returns a diagnostic if the expression is malformed, or too large to compile.
pub fn compile_regex(literal: &RegexLit) -> Result<Regex, Diagnostic> {
    build(&translate(literal)?, literal, literal.span)
}

fn build(source: &str, flags: &RegexLit, span: Span) -> Result<Regex, Diagnostic> {
    RegexBuilder::new(source)
        .unicode(false)
        .case_insensitive(flags.ignore_case)
        .dot_matches_new_line(flags.dot_all)
        .multi_line(flags.multi_line)
        .size_limit(SIZE_LIMIT)
        .build()
        .map_err(|error| Diagnostic::error(span, regex_error(&error)))
}

/// The last line of a syntax error says what is wrong; the lines above it draw a pointer.
fn regex_error(error: &regex::Error) -> String {
    if matches!(error, regex::Error::CompiledTooBig(_)) {
        return "the pattern is too large".to_owned();
    }
    let text = error.to_string();
    let reason = text.lines().last().unwrap_or_default();
    let reason = reason.trim_start_matches("error: ");
    format!("invalid regular expression: {reason}")
}

/// Rewrites HARK's syntax into the `regex` crate's where the two differ.
///
/// - A non-ASCII character stands for its UTF-8 bytes.
/// - A `{` that does not start a repetition is an error, as in YARA-X. It is more often a
///   mistake, such as `{1:5}`, than meant.
/// - `{,5}` is `{0,5}`.
/// - Inside a class, `[`, `&&`, `--` and `~~` are ordinary characters.
fn translate(literal: &RegexLit) -> Result<String, Diagnostic> {
    let source = &literal.source;
    let mut out = String::with_capacity(source.len());
    let mut chars = source.char_indices().peekable();
    let mut in_class = false;
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some((_, escaped)) if !escaped.is_ascii() => {
                    push_bytes(&mut out, escaped, in_class, literal)?;
                }
                Some((at, escaped)) => {
                    out.extend(['\\', escaped]);
                    // `\x{7F}`, `\p{L}` and `\b{start}` have braces of their own.
                    let rest = &source[at + 1..];
                    if "xuUpPb".contains(escaped)
                        && rest.starts_with('{')
                        && !(escaped == 'b' && repetition(rest).is_some())
                    {
                        for (_, c) in chars.by_ref() {
                            out.push(c);
                            if c == '}' {
                                break;
                            }
                        }
                    }
                }
                None => out.push('\\'),
            },
            c if !c.is_ascii() => push_bytes(&mut out, c, in_class, literal)?,
            '[' if !in_class => {
                in_class = true;
                out.push('[');
                if chars.next_if(|&(_, c)| c == '^').is_some() {
                    out.push('^');
                }
                // First in a class, these two are ordinary characters.
                if let Some((_, first)) = chars.next_if(|&(_, c)| c == ']' || c == '-') {
                    out.extend(['\\', first]);
                }
            }
            '[' if source[at..].starts_with("[:") && source[at..].contains(":]") => {
                out.push('[');
                for (_, c) in chars.by_ref() {
                    out.push(c);
                    if c == ']' {
                        break;
                    }
                }
            }
            '[' | '&' | '~' if in_class => out.extend(['\\', c]),
            '-' if in_class && source[at + 1..].starts_with('-') => {
                chars.next();
                out.push_str(r"-\-");
            }
            ']' if in_class => {
                in_class = false;
                out.push(']');
            }
            '{' if !in_class => match repetition(&source[at..]) {
                Some("") => out.push_str("{0"),
                Some(_) => out.push('{'),
                None => return Err(stray_brace(&source[at..], literal.span)),
            },
            c => out.push(c),
        }
    }
    Ok(out)
}

fn push_bytes(
    out: &mut String,
    c: char,
    in_class: bool,
    literal: &RegexLit,
) -> Result<(), Diagnostic> {
    if in_class {
        return Err(Diagnostic::error(
            literal.span,
            format!("`{c}` is more than one byte, so it cannot be in a character class"),
        )
        .with_help("write alternatives instead, such as `(é|è)`"));
    }
    out.push_str("(?:");
    push_escaped(out, c.encode_utf8(&mut [0; 4]).as_bytes());
    out.push(')');
    Ok(())
}

/// The lower limit, as written, if the text starts with `{n}`, `{n,}`, `{,m}` or `{n,m}`.
fn repetition(text: &str) -> Option<&str> {
    let (inner, _) = text[1..].split_once('}')?;
    let (min, max) = inner.split_once(',').unwrap_or((inner, ""));
    let is_number = |n: &str| n.bytes().all(|b| b.is_ascii_digit());
    (is_number(min) && is_number(max) && !(min.is_empty() && max.is_empty())).then_some(min)
}

fn stray_brace(text: &str, span: Span) -> Diagnostic {
    let shown = match text.find('}') {
        Some(end) if end < 16 => &text[..=end],
        _ => "{",
    };
    Diagnostic::error(span, format!("`{shown}` is not a repetition")).with_help(
        r"write `\{` for the character itself, or repeat with `{3}`, `{3,}`, `{,5}` or `{3,5}`",
    )
}

fn push_escaped(out: &mut String, bytes: &[u8]) {
    for b in bytes {
        out.push_str(&format!(r"\x{b:02x}"));
    }
}

fn escaped(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 4);
    push_escaped(&mut out, bytes);
    out
}

/// What compiling a pattern produces.
#[derive(Debug, Clone)]
pub(crate) struct CompiledPattern {
    pub(crate) matcher: Matcher,

    /// Whether every match contains some byte that is known in advance.
    pub(crate) has_fixed_bytes: bool,
}

/// Compiles a pattern definition.
pub(crate) fn compile(pattern: &Pattern) -> Result<CompiledPattern, Diagnostic> {
    check_modifiers(pattern)?;
    let has = |wanted: Modifier| pattern.modifiers.iter().any(|(found, _)| *found == wanted);
    let fullword = has(Modifier::Fullword);
    let mut flags = RegexLit {
        source: String::new(),
        ignore_case: has(Modifier::Nocase),
        dot_all: false,
        multi_line: false,
        span: pattern.name.span,
    };
    match &pattern.kind {
        PatternKind::Text(text) => {
            if text.value.is_empty() {
                return Err(Diagnostic::error(text.span, "the pattern is empty"));
            }
            let (source, wide) = text_source(&text.value, text.span, &pattern.modifiers)?;
            let fullword = if fullword {
                let is_xored = pattern
                    .modifiers
                    .iter()
                    .any(|(modifier, _)| matches!(modifier, Modifier::Xor(..)));
                let xored = text.value.first().copied().filter(|_| is_xored);
                Fullword::Check { wide, xored }
            } else {
                Fullword::No
            };
            Ok(CompiledPattern {
                matcher: Matcher {
                    regex: build(&source, &flags, text.span)?,
                    fullword,
                },
                has_fixed_bytes: true,
            })
        }
        PatternKind::Regex(literal) => {
            flags.ignore_case |= literal.ignore_case;
            flags.dot_all = literal.dot_all;
            flags.multi_line = literal.multi_line;
            let source = translate(literal)?;
            // Compiled alone first, so that a mistake is not reported in terms of the
            // wrapped expression.
            let mut regex = build(&source, &flags, literal.span)?;
            let has_fixed_bytes = has_fixed_bytes(&source, &flags);
            let mut boundary = Fullword::No;
            if fullword {
                let other = "[^0-9A-Za-z]";
                let rest = format!(r"{other}({source})(?:\z|{other})");
                let first = format!(r"(?:\A|{other})({source})(?:\z|{other})");
                regex = build(&first, &flags, literal.span)?;
                boundary = Fullword::Group {
                    rest: Box::new(build(&rest, &flags, literal.span)?),
                };
            }
            Ok(CompiledPattern {
                matcher: Matcher {
                    regex,
                    fullword: boundary,
                },
                has_fixed_bytes,
            })
        }
        PatternKind::Hex(nodes, span) => {
            let mut source = String::new();
            push_hex(&mut source, nodes);
            Ok(CompiledPattern {
                has_fixed_bytes: has_fixed_bytes(&source, &flags),
                matcher: Matcher {
                    regex: build(&source, &flags, *span)?,
                    fullword: Fullword::No,
                },
            })
        }
    }
}

fn check_modifiers(pattern: &Pattern) -> Result<(), Diagnostic> {
    let is_encoding = |modifier: Modifier| {
        matches!(
            modifier,
            Modifier::Wide
                | Modifier::Xor(..)
                | Modifier::Base64
                | Modifier::Base64Url
                | Modifier::Urlenc
                | Modifier::Hexenc
        )
    };
    let conflict = |a: Modifier, b: Modifier| {
        let base64 = |modifier| matches!(modifier, Modifier::Base64 | Modifier::Base64Url);
        match (a, b) {
            (a, b) if is_encoding(a) && is_encoding(b) => !(base64(a) && base64(b)),
            (Modifier::Nocase, other) | (other, Modifier::Nocase) => {
                is_encoding(other) && other != Modifier::Wide
            }
            (Modifier::Fullword, other) | (other, Modifier::Fullword) => base64(other),
            _ => false,
        }
    };
    for (index, &(modifier, span)) in pattern.modifiers.iter().enumerate() {
        let applies = match &pattern.kind {
            PatternKind::Text(_) => true,
            PatternKind::Regex(_) => matches!(
                modifier,
                Modifier::Nocase | Modifier::Fullword | Modifier::Private | Modifier::Redact
            ),
            PatternKind::Hex(..) => matches!(modifier, Modifier::Private | Modifier::Redact),
        };
        if !applies {
            let kind = match &pattern.kind {
                PatternKind::Regex(_) => "a regular expression",
                _ => "a byte pattern",
            };
            return Err(Diagnostic::error(
                span,
                format!("`{modifier}` does not apply to {kind}"),
            ));
        }
        for &(earlier, _) in &pattern.modifiers[..index] {
            if std::mem::discriminant(&earlier) == std::mem::discriminant(&modifier) {
                return Err(Diagnostic::error(span, format!("`{modifier}` is repeated")));
            }
            if conflict(earlier, modifier) {
                return Err(Diagnostic::error(
                    span,
                    format!("`{modifier}` cannot be combined with `{earlier}`"),
                ));
            }
        }
    }
    Ok(())
}

/// The expression for a text pattern, and the text as UTF-16LE if `wide` applies.
fn text_source(
    text: &[u8],
    span: Span,
    modifiers: &[(Modifier, Span)],
) -> Result<(String, Option<Vec<u8>>), Diagnostic> {
    let mut forms = Vec::new();
    let mut wide = None;
    for &(modifier, _) in modifiers {
        match modifier {
            Modifier::Wide => {
                let form = utf16le(text);
                forms.push(escaped(&form));
                wide = Some(form);
            }
            Modifier::Xor(low, high) => forms.extend(
                (low..=high).map(|key| escaped(&text.iter().map(|b| b ^ key).collect::<Vec<_>>())),
            ),
            Modifier::Base64 | Modifier::Base64Url => {
                if text.len() < MIN_BASE64_LEN {
                    return Err(Diagnostic::error(
                        span,
                        format!("`{modifier}` needs at least {MIN_BASE64_LEN} bytes of text"),
                    ));
                }
                let url_safe = modifier == Modifier::Base64Url;
                forms.extend(
                    base64_forms(text, url_safe)
                        .iter()
                        .map(|form| escaped(form)),
                );
            }
            Modifier::Urlenc => forms.push(
                text.iter()
                    .map(|b| format!(r"(?:\x{b:02x}|%(?i:{b:02x}))"))
                    .collect(),
            ),
            Modifier::Hexenc => forms.push(text.iter().map(|b| format!("(?i:{b:02x})")).collect()),
            _ => {}
        }
    }
    let ascii = modifiers.iter().any(|(m, _)| *m == Modifier::Ascii);
    if forms.is_empty() || (wide.is_some() && ascii) {
        forms.push(escaped(text));
    }
    Ok((forms.join("|"), wide))
}

fn utf16le(text: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(text) {
        Ok(text) => text.encode_utf16().flat_map(u16::to_le_bytes).collect(),
        Err(_) => text.iter().flat_map(|&b| [b, 0]).collect(),
    }
}

/// The characters that `text` always gives inside Base64 data, for each of the three ways
/// it can line up with groups of three bytes.
fn base64_forms(text: &[u8], url_safe: bool) -> Vec<Vec<u8>> {
    let alphabet: &[u8; 64] = if url_safe {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_"
    } else {
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/"
    };
    (0..3)
        .map(|shift| {
            let mut bytes = vec![0; shift];
            bytes.extend_from_slice(text);
            let bits = bytes.len() * 8;
            // Characters that mix in bits of the bytes around the text are left out.
            let first = (shift * 8).div_ceil(6);
            (first..bits / 6)
                .map(|at| {
                    let bit = at * 6;
                    let high = u16::from(bytes[bit / 8]) << 8;
                    let low = u16::from(bytes.get(bit / 8 + 1).copied().unwrap_or(0));
                    alphabet[usize::from((high | low) >> (10 - bit % 8) & 0x3f)]
                })
                .collect()
        })
        .collect()
}

fn push_hex(out: &mut String, nodes: &[HexNode]) {
    for node in nodes {
        match node {
            HexNode::Byte {
                value,
                mask,
                negated,
            } => push_byte_class(out, |b| (b & mask == *value) != *negated),
            // As few bytes as possible, as in YARA.
            HexNode::Jump { min, max } => {
                out.push_str(&format!(r"[\x00-\xff]{{{min},{max}}}?"));
            }
            HexNode::Alternatives(options) => {
                out.push_str("(?:");
                for (index, option) in options.iter().enumerate() {
                    if index > 0 {
                        out.push('|');
                    }
                    push_hex(out, option);
                }
                out.push(')');
            }
        }
    }
}

fn push_byte_class(out: &mut String, accept: impl Fn(u8) -> bool) {
    let accepted: Vec<u8> = (0..=u8::MAX).filter(|&b| accept(b)).collect();
    if let [only] = accepted.as_slice() {
        push_escaped(out, &[*only]);
        return;
    }
    out.push('[');
    for run in accepted.chunk_by(|a, b| a + 1 == *b) {
        if let (Some(first), Some(last)) = (run.first(), run.last()) {
            out.push_str(&format!(r"\x{first:02x}-\x{last:02x}"));
        }
    }
    out.push(']');
}

fn has_fixed_bytes(source: &str, flags: &RegexLit) -> bool {
    regex_syntax::ParserBuilder::new()
        .unicode(false)
        .utf8(false)
        .case_insensitive(flags.ignore_case)
        .dot_matches_new_line(flags.dot_all)
        .multi_line(flags.multi_line)
        .build()
        .parse(source)
        .is_ok_and(|hir| requires_byte(&hir))
}

fn requires_byte(hir: &Hir) -> bool {
    match hir.kind() {
        HirKind::Literal(_) => true,
        // Two choices are a letter in either case.
        HirKind::Class(Class::Bytes(class)) => {
            class.iter().map(|range| range.len()).sum::<usize>() <= 2
        }
        HirKind::Class(Class::Unicode(class)) => {
            class.iter().map(|range| range.len()).sum::<usize>() <= 2
        }
        HirKind::Repetition(repetition) => repetition.min > 0 && requires_byte(&repetition.sub),
        HirKind::Capture(capture) => requires_byte(&capture.sub),
        HirKind::Concat(parts) => parts.iter().any(requires_byte),
        HirKind::Alternation(options) => options.iter().all(requires_byte),
        HirKind::Empty | HirKind::Look(_) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hark_syntax::ast::Item;
    use hark_syntax::span::FileId;

    fn try_compile(definition: &str) -> Result<CompiledPattern, Diagnostic> {
        let src = format!("rule t {{ patterns: $a = {definition} condition: $a }}");
        let file = hark_syntax::parse(FileId(0), &src).map_err(|mut errors| errors.remove(0))?;
        let Some(Item::Rule(rule)) = file.items.first() else {
            panic!("expected a rule");
        };
        compile(&rule.patterns[0])
    }

    fn find(definition: &str, haystack: &[u8]) -> Vec<(usize, usize)> {
        let matcher = try_compile(definition).unwrap().matcher;
        let mut out = Vec::new();
        let mut from = 0;
        while let Some(found) = matcher.find_at(haystack, from) {
            from = found.end;
            out.push((found.start, found.len()));
        }
        out
    }

    #[test]
    fn text_is_literal_and_does_not_overlap() {
        assert_eq!(find(r#""aa""#, b"aaaaa"), [(0, 2), (2, 2)]);
        assert_eq!(find(r#""a.c""#, b"abca.c"), [(3, 3)]);
        assert_eq!(find(r#""KEY" nocase"#, b"key Key"), [(0, 3), (4, 3)]);
        assert_eq!(find(r#""\xff\x00""#, b"\xff\x00"), [(0, 2)]);
    }

    #[test]
    fn fullword_looks_at_letters_and_digits_only() {
        assert_eq!(
            find(r#""foo" fullword"#, b"foo foobar _foo_ 1foo foo"),
            [(0, 3), (12, 3), (22, 3)]
        );
        // The longer alternative is the one that ends at a boundary.
        assert_eq!(find("/foo|foobar/ fullword", b"foobar"), [(0, 6)]);
        assert_eq!(find("/fo+/ fullword", b"foo foo xfoo"), [(0, 3), (4, 3)]);
        assert_eq!(
            find("/-a-/ fullword", b"-a--a--a-"),
            [(0, 3), (3, 3), (6, 3)]
        );
        assert_eq!(find("/a+/ fullword", &[b'a'; 5]), [(0, 5)]);
        assert_eq!(find("/-/ fullword", b"---"), [(0, 1), (1, 1), (2, 1)]);
    }

    #[test]
    fn wide_text_is_utf16() {
        assert_eq!(find(r#""ab" wide"#, b"ab a\0b\0"), [(3, 4)]);
        assert_eq!(find(r#""ab" wide ascii"#, b"ab a\0b\0"), [(0, 2), (3, 4)]);
        assert_eq!(
            find(r#""ab" wide fullword"#, b"a\0b\0c\0a\0b\0 \0a\0b\0"),
            [(12, 4)]
        );
        assert_eq!(
            find(r#""a" wide fullword nocase"#, b"A\0 \0a\0"),
            [(0, 2), (4, 2)]
        );
    }

    #[test]
    fn encodings_find_the_encoded_text() {
        let xored: Vec<u8> = b"secret".iter().map(|b| b ^ 0x17).collect();
        assert_eq!(find(r#""secret" xor"#, &xored), [(0, 6)]);
        assert_eq!(find(r#""secret" xor(0x01-0x16)"#, &xored), []);
        assert_eq!(
            find(r#""a b" urlenc"#, b"a b a%20b %61%20%62"),
            [(0, 3), (4, 5), (10, 9)]
        );
        // The bytes around the text are part of what was encoded.
        let encode = |text: &[u8]| text.iter().map(|b| b ^ 1).collect::<Vec<u8>>();
        let word = r#""mississippi" xor(0x01-0x01) fullword"#;
        assert_eq!(find(word, &encode(b"zmississippiz")), []);
        assert_eq!(find(word, &encode(b" mississippi ")), [(1, 11)]);
        assert_eq!(find(r#""jk" urlenc"#, b"%6A%6b"), [(0, 6)]);
        assert_eq!(find(r#""jk" hexenc"#, b"jk 6A6b"), [(3, 4)]);
    }

    #[test]
    fn base64_is_found_at_every_alignment() {
        // "cardnumber" after zero, one and two other bytes.
        for encoded in [
            "Y2FyZG51bWJlcg==",
            "eGNhcmRudW1iZXI=",
            "eHhjYXJkbnVtYmVyeQ==",
        ] {
            assert_eq!(
                find(r#""cardnumber" base64"#, encoded.as_bytes()).len(),
                1,
                "{encoded}"
            );
        }
        assert_eq!(find(r#""cardnumber" base64"#, b"cardnumber"), []);
        // 0xfb 0xff 0xbf is "+/+/".
        assert_eq!(find(r#""\xfb\xff\xbf" base64"#, b"+/+/ -_-_"), [(0, 4)]);
        assert_eq!(
            find(r#""\xfb\xff\xbf" base64 base64url"#, b"+/+/ -_-_"),
            [(0, 4), (5, 4)]
        );
        assert!(try_compile(r#""ab" base64"#).is_err());
    }

    #[test]
    fn byte_patterns_support_every_form() {
        assert_eq!(find("{ 4D 5A [2-4] 00 }", b"MZab\0\0"), [(0, 5)]);
        assert_eq!(find("{ 4? ?1 ~00 }", b"\x4f\x51\x00\x40\x01\x02"), [(3, 3)]);
        assert_eq!(
            find("{ 7F (01 | 02 03) }", b"\x7f\x02\x03\x7f\x01"),
            [(0, 3), (3, 2)]
        );
        assert_eq!(find("{ 0A ?? 0A }", b"\n\n\n"), [(0, 3)]);
    }

    #[test]
    fn a_brace_is_a_repetition_or_escaped() {
        assert_eq!(find(r#"/\{"a":{1}/"#, br#"{"a":"#), [(0, 5)]);
        assert_eq!(find("/^a.{,5}x/", b"ab:80x"), [(0, 6)]);
        assert_eq!(find("/a{2,}b{1,2}[{}]/", b"aaabb{"), [(0, 6)]);
        assert_eq!(find(r"/\x{7F}\b{start}a\b{1}/", b"\x7fa"), [(0, 2)]);
        for bad in [
            r#"/{"a/"#,
            "/[0-9]{1:5}/",
            "/a{,N}/",
            "/a{,}/",
            "/a{}/",
            "/a{1/",
            r"/\d{é}/",
        ] {
            let error = try_compile(bad).unwrap_err();
            assert!(
                error.message.contains("is not a repetition"),
                "{bad}: {error:?}"
            );
        }
    }

    #[test]
    fn regexes_follow_the_specification_where_the_crate_differs() {
        assert_eq!(find("/é+/", "éé".as_bytes()), [(0, 4)]);
        assert_eq!(find("/[[a]+/", b"[a["), [(0, 3)]);
        assert_eq!(find("/[a&&b]+/", b"a&b"), [(0, 3)]);
        assert_eq!(find("/[]a]+/", b"a]"), [(0, 2)]);
        assert_eq!(find("/[[:digit:]_]+/", b"a1_"), [(1, 2)]);
        assert_eq!(find("/[+--]+/", b"+,-."), [(0, 3)]);
        assert_eq!(find("/a.b/", b"a\nb a\xffb"), [(4, 3)]);
        assert_eq!(find("/^b$/m", b"a\nb\nc"), [(2, 1)]);
        assert_eq!(find("/x*/", b"axxb"), [(1, 2)]);
        for bad in ["/(?=a)/", r"/(a)\1/", "/[é]/", "/(/", r"/\w{1000}{1000}/"] {
            assert!(try_compile(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn modifiers_that_conflict_are_errors() {
        for bad in [
            r#""abc" nocase xor"#,
            r#""abc" base64 fullword"#,
            r#""abc" wide hexenc"#,
            r#""abc" base64 urlenc"#,
            r#""abc" nocase nocase"#,
            "/abc/ wide",
            "{ 01 } nocase",
        ] {
            assert!(try_compile(bad).is_err(), "{bad}");
        }
        assert!(try_compile(r#""abc" nocase wide ascii fullword redact private"#).is_ok());
    }

    #[test]
    fn fixed_bytes_are_recognized() {
        let fixed = |definition: &str| try_compile(definition).unwrap().has_fixed_bytes;
        assert!(fixed("/api[_-]?key/i"));
        assert!(fixed(r"/\w+@\w+/"));
        assert!(!fixed(r"/\w{20,}/"));
        assert!(!fixed("/(abc)?/"));
        assert!(!fixed("{ ?? [2] 4? }"));
        assert!(fixed("{ ?? 4D }"));
    }
}
