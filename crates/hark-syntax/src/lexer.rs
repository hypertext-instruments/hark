//! Splits rule text into tokens.
//!
//! The lexer is context-sensitive in one place: `{` starts a byte pattern only directly
//! after `$name =`, which cannot occur outside the `patterns` section.

use crate::diagnostic::Diagnostic;
use crate::span::{FileId, Span};

/// The words that cannot be used as names.
pub const RESERVED: &[&str] = &[
    "all",
    "and",
    "any",
    "ascii",
    "at",
    "base64",
    "base64url",
    "bool",
    "condition",
    "const",
    "contains",
    "defined",
    "endswith",
    "entry",
    "external",
    "false",
    "for",
    "fullword",
    "global",
    "hexenc",
    "icontains",
    "iendswith",
    "iequals",
    "import",
    "in",
    "include",
    "istartswith",
    "list",
    "log",
    "matches",
    "meta",
    "nocase",
    "none",
    "not",
    "number",
    "of",
    "or",
    "page",
    "patterns",
    "private",
    "redact",
    "rule",
    "scope",
    "select",
    "startswith",
    "string",
    "them",
    "true",
    "urlenc",
    "where",
    "wide",
    "with",
    "within",
    "xor",
];

/// Whether `word` is reserved.
#[must_use]
pub fn is_reserved(word: &str) -> bool {
    RESERVED.binary_search(&word).is_ok()
}

/// The kinds of token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(
    missing_docs,
    reason = "the punctuation variants are named for what they are"
)]
pub enum TokenKind {
    /// A name or a reserved word.
    Name,

    /// A number, with its unit suffix.
    Number,

    /// A quoted string.
    Str,

    /// A regular expression with its slashes and flags.
    Regex,

    /// A byte pattern with its braces.
    Hex,

    /// `$name`, or `$` alone.
    PatternId,

    /// `$name*`.
    PatternWild,

    /// `#name`, or `#` alone.
    CountId,

    /// `@name`, or `@` alone.
    OffsetId,

    /// `!name`, or `!` alone.
    LengthId,

    /// A comment. Only [`tokenize_with_comments`] produces these.
    Comment,

    LBrace,
    RBrace,
    LParen,
    RParen,
    LBracket,
    RBracket,
    Colon,
    Comma,
    Dot,
    DotDot,
    Assign,
    EqEq,
    NotEq,
    Lt,
    Le,
    Gt,
    Ge,
    Plus,
    Minus,
    Arrow,
    Star,
    Backslash,
    Percent,
    Coalesce,

    /// The end of the file.
    Eof,
}

/// A token and where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Token {
    /// What the token is.
    pub kind: TokenKind,

    /// Where the token is.
    pub span: Span,
}

/// Splits `src` into tokens, dropping comments. The last token is always
/// [`TokenKind::Eof`].
///
/// # Errors
///
/// Returns a diagnostic at the first text that is not a token.
pub fn tokenize(file: FileId, src: &str) -> Result<Vec<Token>, Diagnostic> {
    let mut tokens = tokenize_with_comments(file, src)?;
    tokens.retain(|token| token.kind != TokenKind::Comment);
    Ok(tokens)
}

/// Splits `src` into tokens, keeping comments.
///
/// # Errors
///
/// Returns a diagnostic at the first text that is not a token.
pub fn tokenize_with_comments(file: FileId, src: &str) -> Result<Vec<Token>, Diagnostic> {
    let mut lexer = Lexer::new(file, src);
    let mut tokens = Vec::new();
    loop {
        let token = lexer.next()?;
        tokens.push(token);
        if token.kind == TokenKind::Eof {
            return Ok(tokens);
        }
    }
}

/// Splits `src` into tokens, dropping comments and text that is not a token.
pub(crate) fn tokenize_leniently(file: FileId, src: &str) -> Vec<Token> {
    let mut lexer = Lexer::new(file, src);
    let mut tokens = Vec::new();
    loop {
        match lexer.next() {
            Ok(token) if token.kind == TokenKind::Comment => {}
            Ok(token) => {
                tokens.push(token);
                if token.kind == TokenKind::Eof {
                    return tokens;
                }
            }
            Err(_) => lexer.skip_bad_text(),
        }
    }
}

/// Whether text written at the end of `src` would be code, rather than a part of a string,
/// a regular expression, a byte pattern or a comment.
pub(crate) fn ends_in_code(src: &str) -> bool {
    let mut lexer = Lexer::new(FileId(0), src);
    loop {
        match lexer.next() {
            Ok(token) if token.kind == TokenKind::Eof => return true,
            Ok(token) if token.kind == TokenKind::Comment && token.span.end == src.len() => {
                return src[token.span.start..].starts_with("/*");
            }
            Ok(_) => {}
            Err(_) => {
                lexer.skip_bad_text();
                if lexer.pos == src.len() {
                    return false;
                }
            }
        }
    }
}

struct Lexer<'a> {
    file: FileId,
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,

    /// The kinds of the last two tokens that are not comments.
    last: [TokenKind; 2],
}

impl<'a> Lexer<'a> {
    fn new(file: FileId, src: &'a str) -> Self {
        Self {
            file,
            src,
            bytes: src.as_bytes(),
            pos: if src.starts_with('\u{feff}') { 3 } else { 0 },
            last: [TokenKind::Eof; 2],
        }
    }

    /// Moves on after an error, so that the text behind it can be read.
    fn skip_bad_text(&mut self) {
        self.last = [TokenKind::Eof; 2];
        let rest = &self.src[self.pos..];
        if rest.starts_with("/*") {
            self.pos = self.src.len();
        } else if !rest.starts_with('\n') {
            self.pos += rest.chars().next().map_or(0, char::len_utf8);
        }
    }

    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.pos + ahead).copied().unwrap_or(0)
    }

    fn span_from(&self, start: usize) -> Span {
        Span::new(self.file, start, self.pos)
    }

    fn error(&self, start: usize, message: impl Into<String>) -> Diagnostic {
        let mut end = self.pos.max(start + 1).min(self.src.len());
        while !self.src.is_char_boundary(end) {
            end += 1;
        }
        Diagnostic::error(Span::new(self.file, start, end), message)
    }

    fn take_while(&mut self, accept: impl Fn(u8) -> bool) {
        while self.pos < self.bytes.len() && accept(self.bytes[self.pos]) {
            self.pos += 1;
        }
    }

    fn next(&mut self) -> Result<Token, Diagnostic> {
        self.take_while(|b| b.is_ascii_whitespace());
        let start = self.pos;
        let hex_allowed = self.last == [TokenKind::PatternId, TokenKind::Assign];
        let kind = if start >= self.bytes.len() {
            TokenKind::Eof
        } else {
            self.kind(start, hex_allowed)?
        };
        if kind != TokenKind::Comment {
            self.last = [self.last[1], kind];
        }
        Ok(Token {
            kind,
            span: self.span_from(start),
        })
    }

    fn kind(&mut self, start: usize, hex_allowed: bool) -> Result<TokenKind, Diagnostic> {
        match self.peek(0) {
            b'/' if self.peek(1) == b'/' => {
                self.take_while(|b| b != b'\n');
                Ok(TokenKind::Comment)
            }
            b'/' if self.peek(1) == b'*' => self.block_comment(start),
            b'/' => self.regex(start),
            b'"' => self.string(start),
            b'{' if hex_allowed => self.hex(start),
            b'0'..=b'9' => self.number(start),
            b if is_name_start(b) => {
                self.take_while(is_name_byte);
                Ok(TokenKind::Name)
            }
            b'$' => {
                self.pos += 1;
                self.take_while(is_name_byte);
                if self.peek(0) == b'*' {
                    self.pos += 1;
                    return Ok(TokenKind::PatternWild);
                }
                Ok(TokenKind::PatternId)
            }
            b'#' => Ok(self.sigil(TokenKind::CountId)),
            b'@' => Ok(self.sigil(TokenKind::OffsetId)),
            b'!' if self.peek(1) != b'=' => Ok(self.sigil(TokenKind::LengthId)),
            _ => self.punctuation(start),
        }
    }

    fn sigil(&mut self, kind: TokenKind) -> TokenKind {
        self.pos += 1;
        self.take_while(is_name_byte);
        kind
    }

    fn punctuation(&mut self, start: usize) -> Result<TokenKind, Diagnostic> {
        let (len, kind) = match (self.peek(0), self.peek(1)) {
            (b'.', b'.') => (2, TokenKind::DotDot),
            (b'=', b'=') => (2, TokenKind::EqEq),
            (b'!', b'=') => (2, TokenKind::NotEq),
            (b'<', b'=') => (2, TokenKind::Le),
            (b'>', b'=') => (2, TokenKind::Ge),
            (b'-', b'>') => (2, TokenKind::Arrow),
            (b'?', b'?') => (2, TokenKind::Coalesce),
            (b'{', _) => (1, TokenKind::LBrace),
            (b'}', _) => (1, TokenKind::RBrace),
            (b'(', _) => (1, TokenKind::LParen),
            (b')', _) => (1, TokenKind::RParen),
            (b'[', _) => (1, TokenKind::LBracket),
            (b']', _) => (1, TokenKind::RBracket),
            (b':', _) => (1, TokenKind::Colon),
            (b',', _) => (1, TokenKind::Comma),
            (b'.', _) => (1, TokenKind::Dot),
            (b'=', _) => (1, TokenKind::Assign),
            (b'<', _) => (1, TokenKind::Lt),
            (b'>', _) => (1, TokenKind::Gt),
            (b'+', _) => (1, TokenKind::Plus),
            (b'-', _) => (1, TokenKind::Minus),
            (b'*', _) => (1, TokenKind::Star),
            (b'\\', _) => (1, TokenKind::Backslash),
            (b'%', _) => (1, TokenKind::Percent),
            _ => {
                let c = self.src[start..].chars().next().unwrap_or_default();
                return Err(self.error(start, format!("unexpected character `{c}`")));
            }
        };
        self.pos += len;
        Ok(kind)
    }

    fn block_comment(&mut self, start: usize) -> Result<TokenKind, Diagnostic> {
        match self.src[start + 2..].find("*/") {
            Some(len) => {
                self.pos = start + 2 + len + 2;
                Ok(TokenKind::Comment)
            }
            None => Err(self.error(start, "unterminated block comment")),
        }
    }

    /// Consumes up to and including `close`, treating `\x` as one unit.
    fn quoted(&mut self, start: usize, close: u8, what: &str) -> Result<(), Diagnostic> {
        self.pos += 1;
        loop {
            match self.peek(0) {
                b if b == close && self.pos < self.bytes.len() => {
                    self.pos += 1;
                    return Ok(());
                }
                b'\\' if self.pos + 1 < self.bytes.len() && self.peek(1) != b'\n' => self.pos += 2,
                b'\n' | b'\\' => return Err(self.error(start, format!("unterminated {what}"))),
                _ if self.pos >= self.bytes.len() => {
                    return Err(self.error(start, format!("unterminated {what}")));
                }
                _ => self.pos += 1,
            }
        }
    }

    fn string(&mut self, start: usize) -> Result<TokenKind, Diagnostic> {
        self.quoted(start, b'"', "string")?;
        Ok(TokenKind::Str)
    }

    fn regex(&mut self, start: usize) -> Result<TokenKind, Diagnostic> {
        self.quoted(start, b'/', "regular expression")
            .map_err(|error| {
                error.with_help("`/` starts a regular expression; divide with `\\`")
            })?;
        let flags = self.pos;
        self.take_while(is_name_byte);
        if self.src[flags..self.pos].contains(|c| !matches!(c, 'i' | 's' | 'm')) {
            return Err(self
                .error(flags, "unknown regular expression flag")
                .with_help("the flags are `i`, `s` and `m`"));
        }
        Ok(TokenKind::Regex)
    }

    fn hex(&mut self, start: usize) -> Result<TokenKind, Diagnostic> {
        self.pos += 1;
        self.take_while(|b| {
            b.is_ascii_hexdigit() || b.is_ascii_whitespace() || b"?~|()[]-".contains(&b)
        });
        if self.peek(0) == b'}' {
            self.pos += 1;
            return Ok(TokenKind::Hex);
        }
        if self.pos >= self.bytes.len() {
            return Err(self.error(start, "unterminated byte pattern"));
        }
        let at = self.pos;
        let c = self.src[at..].chars().next().unwrap_or_default();
        Err(self.error(at, format!("`{c}` is not allowed in a byte pattern")))
    }

    fn number(&mut self, start: usize) -> Result<TokenKind, Diagnostic> {
        if self.peek(0) == b'0' && self.peek(1) == b'x' {
            self.pos += 2;
            self.take_while(|b| b.is_ascii_hexdigit());
            if self.pos == start + 2 {
                return Err(self.error(start, "expected hexadecimal digits after `0x`"));
            }
        } else {
            self.take_while(|b| b.is_ascii_digit());
            if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() {
                self.pos += 1;
                self.take_while(|b| b.is_ascii_digit());
            }
        }
        let suffix = self.pos;
        self.take_while(is_name_byte);
        let hex = self.src[start..].starts_with("0x");
        let known = matches!(
            &self.src[suffix..self.pos],
            "" | "ms" | "s" | "m" | "h" | "d" | "KB" | "MB"
        );
        if !known || (hex && self.pos != suffix) {
            return Err(self
                .error(suffix, "unknown number suffix")
                .with_help("the suffixes are `ms`, `s`, `m`, `h`, `d`, `KB` and `MB`"));
        }
        Ok(TokenKind::Number)
    }
}

fn is_name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_name_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(src: &str) -> Vec<TokenKind> {
        let tokens = tokenize(FileId(0), src).unwrap();
        tokens.iter().map(|token| token.kind).collect()
    }

    #[test]
    fn reserved_words_are_sorted() {
        assert!(RESERVED.is_sorted());
    }

    #[test]
    fn brace_is_a_byte_pattern_only_after_a_pattern_definition() {
        use TokenKind::{Assign, Eof, Hex, LBrace, Name, PatternId, RBrace};
        assert_eq!(kinds("$a = { 4D ?? }"), [PatternId, Assign, Hex, Eof]);
        assert_eq!(kinds("rule a { }"), [Name, Name, LBrace, RBrace, Eof]);
    }

    #[test]
    fn length_and_not_equal_differ() {
        use TokenKind::{Eof, LengthId, Name, NotEq};
        assert_eq!(kinds("!a != b"), [LengthId, NotEq, Name, Eof]);
    }

    #[test]
    fn ranges_are_not_decimals() {
        use TokenKind::{DotDot, Eof, Number};
        assert_eq!(kinds("0..30s"), [Number, DotDot, Number, Eof]);
        assert_eq!(kinds("1.5KB"), [Number, Eof]);
    }

    #[test]
    fn comments_and_expressions_share_a_slash() {
        use TokenKind::{Eof, Regex};
        assert_eq!(kinds("/a\\/b/i // c\n/* d */"), [Regex, Eof]);
    }

    #[test]
    fn reading_goes_on_after_bad_text() {
        use TokenKind::{Eof, Name};
        for src in [
            "a \"bc\n d",
            "a ^ d",
            "a é d",
            "a 5min d",
            "a /b\nd",
            "a \"\\\n d",
        ] {
            let tokens = tokenize_leniently(FileId(0), src);
            let kinds: Vec<_> = tokens.iter().map(|token| token.kind).collect();
            assert_eq!(kinds, [Name, Name, Eof], "{src}");
        }
        assert_eq!(tokenize_leniently(FileId(0), "a /* b").len(), 2);
    }

    #[test]
    fn code_is_told_from_text() {
        for src in [
            "",
            "a ",
            "a.",
            "\"b\"",
            "/* c */",
            "// c\n",
            "$a = { 4D }",
            "\"b\n a",
        ] {
            assert!(ends_in_code(src), "{src}");
        }
        for src in [
            "\"",
            "a \"b",
            "a /b",
            "/* c",
            "// c",
            "//",
            "$a = { 4D",
            "\"\\",
        ] {
            assert!(!ends_in_code(src), "{src}");
        }
    }

    #[test]
    fn bad_text_is_reported() {
        for src in [
            "\"abc",
            "/abc",
            "5min",
            "0x",
            "/a/x",
            "^",
            "é",
            "$a = { 4G }",
            "/* x",
            "\"\\",
        ] {
            assert!(tokenize(FileId(0), src).is_err(), "{src}");
        }
    }
}
