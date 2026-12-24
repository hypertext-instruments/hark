//! Turns the text of literal tokens into values.

use crate::ast::{HexNode, Number, Regex};
use crate::diagnostic::Diagnostic;
use crate::span::Span;

/// The deepest that `( | )` groups may nest in a byte pattern.
const MAX_HEX_NESTING: usize = 16;

/// Resolves the escapes of a quoted string token.
pub(crate) fn string(text: &str, span: Span) -> Result<Vec<u8>, Diagnostic> {
    let inner = &text[1..text.len() - 1];
    let mut out = Vec::with_capacity(inner.len());
    let mut chars = inner.char_indices();
    while let Some((at, c)) = chars.next() {
        if c != '\\' {
            out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            continue;
        }
        let bad = |len: usize, message: &str| {
            let start = span.start + 1 + at;
            let end = (start + len).min(span.end - 1);
            Diagnostic::error(Span::new(span.file, start, end), message)
        };
        let rest = &inner[at + 1..];
        match chars.next().map(|(_, c)| c) {
            Some('"') => out.push(b'"'),
            Some('\\') => out.push(b'\\'),
            Some('n') => out.push(b'\n'),
            Some('r') => out.push(b'\r'),
            Some('t') => out.push(b'\t'),
            Some('x') => {
                let byte = rest
                    .get(1..3)
                    .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
                    .and_then(|hex| u8::from_str_radix(hex, 16).ok())
                    .ok_or_else(|| bad(2, "`\\x` needs two hexadecimal digits"))?;
                out.push(byte);
                chars.nth(1);
            }
            Some('u') => {
                let digits = rest
                    .strip_prefix("u{")
                    .and_then(|rest| rest.split_once('}'))
                    .map(|(digits, _)| digits);
                let c = digits
                    .filter(|hex| hex.bytes().all(|b| b.is_ascii_hexdigit()))
                    .and_then(|hex| u32::from_str_radix(hex, 16).ok())
                    .and_then(char::from_u32)
                    .ok_or_else(|| bad(2, "`\\u{...}` needs a Unicode code point"))?;
                out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
                // Skips the opening brace, the digits and the closing brace.
                chars.nth(digits.map_or(0, str::len) + 1);
            }
            other => {
                let len = 1 + other.map_or(0, char::len_utf8);
                return Err(bad(len, "unknown escape")
                    .with_help(r#"the escapes are \", \\, \n, \r, \t, \xNN and \u{N}"#));
            }
        }
    }
    Ok(out)
}

/// Reads a number token, applying its unit.
pub(crate) fn number(text: &str, span: Span) -> Result<Number, Diagnostic> {
    let too_large = || Diagnostic::error(span, "number is too large");
    if let Some(hex) = text.strip_prefix("0x") {
        return i64::from_str_radix(hex, 16)
            .map(Number::Int)
            .map_err(|_error| too_large());
    }
    let digits = text.trim_end_matches(|c: char| c.is_ascii_alphabetic());
    let unit: i32 = match &text[digits.len()..] {
        "s" => 1_000,
        "m" => 60_000,
        "h" => 3_600_000,
        "d" => 86_400_000,
        "KB" => 1_024,
        "MB" => 1_048_576,
        _ => 1,
    };
    if let Some(value) = digits
        .parse::<i64>()
        .ok()
        .and_then(|value| value.checked_mul(i64::from(unit)))
    {
        return Ok(Number::Int(value));
    }
    let value = digits.parse::<f64>().map_err(|_error| too_large())? * f64::from(unit);
    if value.is_finite() {
        Ok(Number::Float(value))
    } else {
        Err(too_large())
    }
}

/// Splits a regular expression token into its source and flags.
pub(crate) fn regex(text: &str, span: Span) -> Regex {
    let close = text.rfind('/').unwrap_or(text.len());
    let flags = &text[close + 1..];
    let body = &text[1..close];
    let mut source = String::with_capacity(body.len());
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('/') => source.push('/'),
                Some(escaped) => {
                    source.push('\\');
                    source.push(escaped);
                }
                None => source.push('\\'),
            }
        } else {
            source.push(c);
        }
    }
    Regex {
        source,
        ignore_case: flags.contains('i'),
        dot_all: flags.contains('s'),
        multi_line: flags.contains('m'),
        span,
    }
}

/// Parses a byte pattern token.
pub(crate) fn hex(text: &str, span: Span) -> Result<Vec<HexNode>, Diagnostic> {
    let mut parser = HexParser {
        bytes: text.as_bytes(),
        pos: 1,
        span,
    };
    let nodes = parser.sequence(0)?;
    if parser.bytes[parser.pos] != b'}' {
        return Err(parser.error(1, "unbalanced byte pattern"));
    }
    Ok(nodes)
}

struct HexParser<'a> {
    bytes: &'a [u8],
    pos: usize,
    span: Span,
}

impl HexParser<'_> {
    fn error(&self, len: usize, message: &str) -> Diagnostic {
        let start = self.span.start + self.pos;
        let end = (start + len).min(self.span.end);
        Diagnostic::error(Span::new(self.span.file, start, end), message)
    }

    /// The next byte that is not whitespace. The token always ends in `}`.
    fn peek(&mut self) -> u8 {
        while self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
        self.bytes[self.pos]
    }

    fn sequence(&mut self, depth: usize) -> Result<Vec<HexNode>, Diagnostic> {
        let mut nodes = Vec::new();
        loop {
            match self.peek() {
                b'(' if depth == MAX_HEX_NESTING => {
                    return Err(self.error(1, "byte pattern nests too deeply"));
                }
                b'(' => nodes.push(self.alternatives(depth + 1)?),
                b'[' => nodes.push(self.jump()?),
                b'~' => {
                    self.pos += 1;
                    let node = self.byte(true)?;
                    nodes.push(node);
                }
                b if b.is_ascii_hexdigit() || b == b'?' => nodes.push(self.byte(false)?),
                b'}' | b')' | b'|' if !nodes.is_empty() => return Ok(nodes),
                _ => return Err(self.error(1, "expected a byte")),
            }
        }
    }

    fn alternatives(&mut self, depth: usize) -> Result<HexNode, Diagnostic> {
        self.pos += 1;
        let mut options = vec![self.sequence(depth)?];
        loop {
            match self.peek() {
                b'|' => {
                    self.pos += 1;
                    options.push(self.sequence(depth)?);
                }
                b')' => {
                    self.pos += 1;
                    return Ok(HexNode::Alternatives(options));
                }
                _ => return Err(self.error(1, "expected `|` or `)`")),
            }
        }
    }

    fn byte(&mut self, negated: bool) -> Result<HexNode, Diagnostic> {
        let mut value = 0;
        let mut mask = 0;
        for at in 0..2 {
            let digit = self.bytes[self.pos + at];
            value <<= 4;
            mask <<= 4;
            match char::from(digit).to_digit(16) {
                Some(nibble) => {
                    value |= u8::try_from(nibble).unwrap_or_default();
                    mask |= 0xf;
                }
                None if digit == b'?' => {}
                None => return Err(self.error(2, "a byte needs two digits")),
            }
        }
        if negated && mask == 0 {
            return Err(self.error(2, "`~??` matches nothing"));
        }
        self.pos += 2;
        Ok(HexNode::Byte {
            value,
            mask,
            negated,
        })
    }

    fn jump(&mut self) -> Result<HexNode, Diagnostic> {
        let len = self.bytes[self.pos..]
            .iter()
            .position(|&b| b == b']')
            .ok_or_else(|| self.error(1, "unterminated jump"))?;
        let inner = String::from_utf8_lossy(&self.bytes[self.pos + 1..self.pos + len]).into_owned();
        let parse = |text: &str| text.trim().parse::<u32>().ok();
        let (min, max) = match inner.split_once('-') {
            Some((_, max)) if max.trim().is_empty() => {
                return Err(self.error(len + 1, "a jump needs an upper limit"));
            }
            Some((min, max)) => (parse(min), parse(max)),
            None => (parse(&inner), parse(&inner)),
        };
        let (Some(min), Some(max)) = (min, max) else {
            return Err(self.error(len + 1, "expected a jump such as `[4]` or `[2-6]`"));
        };
        if min > max {
            return Err(self.error(len + 1, "the jump's limits are reversed"));
        }
        self.pos += len + 1;
        Ok(HexNode::Jump { min, max })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn span(text: &str) -> Span {
        Span::new(crate::span::FileId(0), 0, text.len())
    }

    #[test]
    fn strings_resolve_escapes() {
        let text = r#""a\"\\\n\r\t\xff\u{e9}é""#;
        assert_eq!(
            string(text, span(text)).unwrap(),
            b"a\"\\\n\r\t\xff\xc3\xa9\xc3\xa9"
        );
        for bad in [
            r#""\q""#,
            r#""\x4""#,
            r#""\u{110000}""#,
            r#""\u41""#,
            r#""\x+1""#,
            r#""\é""#,
        ] {
            assert!(string(bad, span(bad)).is_err(), "{bad}");
        }
    }

    #[test]
    fn numbers_apply_units() {
        for (text, want) in [
            ("0x1F", Number::Int(31)),
            ("2s", Number::Int(2_000)),
            ("5ms", Number::Int(5)),
            ("1d", Number::Int(86_400_000)),
            ("100KB", Number::Int(102_400)),
            ("1.5KB", Number::Float(1536.0)),
        ] {
            assert_eq!(number(text, span(text)), Ok(want));
        }
        assert!(number("0xffffffffffffffff", span("0xffffffffffffffff")).is_err());
    }

    #[test]
    fn regexes_unescape_slashes_only() {
        let text = r"/a\/b\\\w/is";
        let regex = regex(text, span(text));
        assert_eq!(regex.source, r"a/b\\\w");
        assert!(regex.ignore_case && regex.dot_all && !regex.multi_line);
    }

    #[test]
    fn hex_parses_every_form() {
        let text = "{ 4D 4? ?? ~00 [2-6][4] (01 | 02 03) }";
        let nodes = hex(text, span(text)).unwrap();
        assert_eq!(nodes.len(), 7);
        assert_eq!(nodes[4], HexNode::Jump { min: 2, max: 6 });
        for bad in [
            "{ }",
            "{ 4 }",
            "{ [4-] }",
            "{ [6-2] }",
            "{ (01 }",
            "{ 01) }",
            "{ ~?? }",
            "{ (|) }",
        ] {
            assert!(hex(bad, span(bad)).is_err(), "{bad}");
        }
    }
}
