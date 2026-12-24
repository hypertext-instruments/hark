//! A recursive descent parser.
//!
//! Written by hand because `{` and `in` change meaning with context, and because it can
//! say what it expected.

use std::cell::RefCell;

use crate::ast::{
    ArithOp, CompareOp, Const, Expr, ExprKind, External, ExternalType, File, Item, MetaValue,
    Modifier, Name, Number, Path, Pattern, PatternKind, PatternSet, PatternSetItem, Quantifier,
    Rule, Scope, Select, Source, Step, StrLit,
};
use crate::diagnostic::Diagnostic;
use crate::lexer::{Token, TokenKind, is_reserved, tokenize, tokenize_leniently};
use crate::literal;
use crate::span::{FileId, Span};

/// The deepest that expressions may nest. It keeps the parser, and everything that walks
/// the tree after it, within a normal thread's stack.
pub const MAX_NESTING: usize = 64;

/// The largest number of errors reported for one file.
const MAX_ERRORS: usize = 20;

/// The words that can follow a pattern.
const MODIFIERS: &[&str] = &[
    "nocase",
    "fullword",
    "wide",
    "ascii",
    "xor",
    "base64",
    "base64url",
    "urlenc",
    "hexenc",
    "private",
    "redact",
];

/// The comparison operators that are words. `in` is not one, since what follows it differs.
const COMPARISONS: &[&str] = &[
    "matches",
    "contains",
    "icontains",
    "startswith",
    "istartswith",
    "endswith",
    "iendswith",
    "iequals",
];

/// Parses a rule file.
///
/// # Errors
///
/// Returns every syntax error found. After an error the parser continues at the next rule
/// or declaration.
pub fn parse(file: FileId, src: &str) -> Result<File, Vec<Diagnostic>> {
    let tokens = tokenize(file, src).map_err(|error| vec![error])?;
    let mut parser = Parser::new(src, tokens);
    let mut items = Vec::new();
    let mut errors = Vec::new();
    while parser.kind() != TokenKind::Eof && errors.len() < MAX_ERRORS {
        match parser.item() {
            Ok(item) => items.push(item),
            Err(error) => {
                errors.push(error);
                parser.recover();
            }
        }
    }
    if errors.is_empty() {
        Ok(File { items })
    } else {
        Err(errors)
    }
}

/// What [`parse_partly`] found.
#[derive(Debug, Clone, Default)]
pub struct Partial {
    /// The items that could be parsed.
    pub file: File,

    /// The reserved words that could stand where the cursor is.
    pub words: Vec<&'static str>,
}

/// Parses what it can of a file that is being written, for an editor.
///
/// `cursor` is where the token of interest starts. An item with an error behind that token
/// is parsed up to it, as if everything left open were closed there. Other items with errors
/// are left out.
#[must_use]
pub fn parse_partly(file: FileId, src: &str, cursor: Option<usize>) -> Partial {
    let mut parser = Parser::new(src, tokenize_leniently(file, src));
    parser.cursor = cursor;
    let mut items = Vec::new();
    while parser.kind() != TokenKind::Eof {
        let start = parser.pos;
        if let Ok(item) = parser.item() {
            items.push(item);
            continue;
        }
        // The error may be that the next item starts too early.
        if parser.pos == start || !parser.at_item() {
            parser.recover();
        }
        let failed = &parser.tokens[start..parser.pos];
        let at = failed
            .iter()
            .position(|token| Some(token.span.start) == cursor);
        if let Some(at) = at {
            parser.end_after(start + at);
            parser.pos = start;
            items.extend(parser.item());
            break;
        }
    }
    let mut words = parser.words.into_inner();
    words.sort_unstable();
    words.dedup();
    Partial {
        file: File { items },
        words,
    }
}

type Parsed<T> = Result<T, Diagnostic>;

struct Parser<'a> {
    src: &'a str,
    tokens: Vec<Token>,
    pos: usize,
    depth: usize,

    /// Where the token starts that an editor asks about.
    cursor: Option<usize>,

    /// The reserved words that the parser looked for at that token.
    words: RefCell<Vec<&'static str>>,

    /// Whether the text was cut off, so that whatever is missing at its end is no error.
    cut_off: bool,
}

impl<'a> Parser<'a> {
    const fn new(src: &'a str, tokens: Vec<Token>) -> Self {
        Self {
            src,
            tokens,
            pos: 0,
            depth: 0,
            cursor: None,
            words: RefCell::new(Vec::new()),
            cut_off: false,
        }
    }

    /// Drops every token after the one at `last`.
    fn end_after(&mut self, last: usize) {
        self.tokens.truncate(last + 1);
        let end = self.tokens[last].span;
        self.tokens.push(Token {
            kind: TokenKind::Eof,
            span: Span::new(end.file, end.end, end.end),
        });
        self.cut_off = true;
        self.depth = 0;
    }

    // Token access.

    fn token_at(&self, ahead: usize) -> Token {
        let last = self.tokens.len() - 1;
        self.tokens[(self.pos + ahead).min(last)]
    }

    fn token(&self) -> Token {
        self.token_at(0)
    }

    fn kind(&self) -> TokenKind {
        self.token().kind
    }

    fn text_of(&self, token: Token) -> &'a str {
        &self.src[token.span.start..token.span.end]
    }

    fn text(&self) -> &'a str {
        self.text_of(self.token())
    }

    fn previous_span(&self) -> Span {
        self.tokens[self.pos.saturating_sub(1)].span
    }

    fn bump(&mut self) -> Token {
        let token = self.token();
        if token.kind != TokenKind::Eof {
            self.pos += 1;
        }
        token
    }

    fn at_word(&self, word: &'static str) -> bool {
        self.word_at(0, word)
    }

    fn word_at(&self, ahead: usize, word: &'static str) -> bool {
        let token = self.token_at(ahead);
        self.offer(token, &[word]);
        token.kind == TokenKind::Name && self.text_of(token) == word
    }

    /// Like [`Self::at_word`], for a word that is no suggestion.
    fn is_word(&self, word: &str) -> bool {
        self.kind() == TokenKind::Name && self.text() == word
    }

    /// Notes that any of `words` could stand in place of `token`.
    fn offer(&self, token: Token, words: &[&'static str]) {
        if self.cursor == Some(token.span.start) && token.kind == TokenKind::Name {
            self.words.borrow_mut().extend(words);
        }
    }

    fn at_cut(&self) -> bool {
        self.cut_off && self.kind() == TokenKind::Eof
    }

    /// Whether `kind` is next, or would be if the text went on.
    fn closes_with(&self, kind: TokenKind) -> bool {
        self.kind() == kind || self.at_cut()
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        let found = self.kind() == kind;
        if found {
            self.bump();
        }
        found
    }

    fn eat_word(&mut self, word: &'static str) -> bool {
        let found = self.at_word(word);
        if found {
            self.bump();
        }
        found
    }

    fn expected(&self, what: &str) -> Diagnostic {
        let token = self.token();
        let found = match token.kind {
            TokenKind::Eof => "the end of the file".to_owned(),
            _ => format!("`{}`", self.text()),
        };
        Diagnostic::error(token.span, format!("expected {what}, found {found}"))
    }

    fn expect(&mut self, kind: TokenKind, what: &str) -> Parsed<Token> {
        if self.closes_with(kind) {
            Ok(self.bump())
        } else {
            Err(self.expected(what))
        }
    }

    fn expect_word(&mut self, word: &'static str) -> Parsed<Token> {
        if self.at_word(word) || self.at_cut() {
            Ok(self.bump())
        } else {
            Err(self.expected(&format!("`{word}`")))
        }
    }

    fn at_item(&self) -> bool {
        ["rule", "const", "external", "include", "import"]
            .iter()
            .any(|word| self.is_word(word))
    }

    /// Skips to what looks like the start of the next item.
    fn recover(&mut self) {
        loop {
            self.bump();
            if self.kind() == TokenKind::Eof || self.at_item() {
                return;
            }
        }
    }

    fn nested<T>(&mut self, parse: impl FnOnce(&mut Self) -> Parsed<T>) -> Parsed<T> {
        if self.depth == MAX_NESTING {
            return Err(Diagnostic::error(
                self.token().span,
                format!("expression nests more than {MAX_NESTING} levels deep"),
            ));
        }
        self.depth += 1;
        let result = parse(self);
        self.depth -= 1;
        result
    }

    // Names and literals.

    /// A name being defined, which cannot be a reserved word.
    fn name(&mut self, what: &str) -> Parsed<Name> {
        let token = self.token();
        if token.kind != TokenKind::Name && !self.at_cut() {
            return Err(self.expected(what));
        }
        let text = self.text();
        if is_reserved(text) {
            return Err(Diagnostic::error(
                token.span,
                format!("expected {what}, but `{text}` is a reserved word"),
            ));
        }
        self.bump();
        Ok(Name {
            text: text.to_owned(),
            span: token.span,
        })
    }

    /// The current token as a name, without its first `sigil` bytes.
    fn sigil_name(&mut self) -> Name {
        let token = self.bump();
        Name {
            text: self.text_of(token)[1..].trim_end_matches('*').to_owned(),
            span: token.span,
        }
    }

    fn string(&mut self, what: &str) -> Parsed<StrLit> {
        if self.at_cut() {
            return Err(self.expected(what));
        }
        let token = self.expect(TokenKind::Str, what)?;
        Ok(StrLit {
            value: literal::string(self.text_of(token), token.span)?,
            span: token.span,
        })
    }

    fn number(&mut self, what: &str) -> Parsed<Number> {
        if self.at_cut() {
            return Err(self.expected(what));
        }
        let token = self.expect(TokenKind::Number, what)?;
        literal::number(self.text_of(token), token.span)
    }

    // Items.

    fn item(&mut self) -> Parsed<Item> {
        if self.eat_word("include") {
            return Ok(Item::Include(self.string("a file name in quotes")?));
        }
        if self.eat_word("import") {
            return Ok(Item::Import(self.string("an extension name in quotes")?));
        }
        if self.eat_word("const") {
            let name = self.name("a constant name")?;
            self.expect(TokenKind::Assign, "`=`")?;
            let value = self.expr()?;
            return Ok(Item::Const(Const { name, value }));
        }
        if self.eat_word("external") {
            return self.external().map(Item::External);
        }
        if ["rule", "private", "global"]
            .iter()
            .any(|word| self.at_word(word))
        {
            return self.rule().map(|rule| Item::Rule(Box::new(rule)));
        }
        Err(self.expected("a rule or a declaration"))
    }

    fn external(&mut self) -> Parsed<External> {
        self.offer(self.token(), &["string", "number", "bool", "list"]);
        let ty = match self.text() {
            "string" => ExternalType::String,
            "number" => ExternalType::Number,
            "bool" => ExternalType::Bool,
            "list" => ExternalType::List,
            _ => return Err(self.expected("`string`, `number`, `bool` or `list`")),
        };
        self.bump();
        let name = self.name("a name for the external value")?;
        let default = if self.eat(TokenKind::Assign) {
            Some(self.expr()?)
        } else {
            None
        };
        Ok(External { ty, name, default })
    }

    fn rule(&mut self) -> Parsed<Rule> {
        let mut private = false;
        let mut global = false;
        loop {
            if self.eat_word("private") {
                private = true;
            } else if self.eat_word("global") {
                global = true;
            } else {
                break;
            }
        }
        self.expect_word("rule")?;
        let name = self.name("a rule name")?;
        let mut tags = Vec::new();
        if self.eat(TokenKind::Colon) {
            tags.push(self.name("a tag")?);
            while self.kind() == TokenKind::Name {
                tags.push(self.name("a tag")?);
            }
        }
        self.expect(TokenKind::LBrace, "`{`")?;

        let meta = if self.section("meta")? {
            self.meta()?
        } else {
            Vec::new()
        };
        let scope = if self.section("scope")? {
            self.scope()?
        } else {
            Scope::Entry
        };
        let patterns = if self.section("patterns")? {
            self.patterns()?
        } else {
            Vec::new()
        };
        let selects = if self.section("select")? {
            self.selects()?
        } else {
            Vec::new()
        };
        if !self.section("condition")? && !self.at_cut() {
            return Err(self.section_error());
        }
        let condition = self.expr()?;
        if !self.closes_with(TokenKind::RBrace) {
            return Err(self.after_expr("`}`"));
        }
        self.bump();
        Ok(Rule {
            private,
            global,
            name,
            tags,
            meta,
            scope,
            patterns,
            selects,
            condition,
        })
    }

    /// Consumes a section header if it is next.
    fn section(&mut self, word: &'static str) -> Parsed<bool> {
        if !self.eat_word(word) {
            return Ok(false);
        }
        self.expect(TokenKind::Colon, "`:`")?;
        Ok(true)
    }

    fn section_error(&self) -> Diagnostic {
        if self.is_word("strings") {
            return self
                .expected("a section")
                .with_help("HARK calls this section `patterns`");
        }
        let misplaced = ["meta", "scope", "patterns", "select"]
            .iter()
            .any(|word| self.is_word(word));
        let error = self.expected("`condition:`");
        if misplaced {
            error.with_help("sections go in the order meta, scope, patterns, select, condition")
        } else {
            error
        }
    }

    fn meta(&mut self) -> Parsed<Vec<(Name, MetaValue)>> {
        let mut meta = Vec::new();
        loop {
            let name = self.name("a meta name")?;
            self.expect(TokenKind::Assign, "`=`")?;
            let value = match self.kind() {
                TokenKind::Str => MetaValue::String(self.string("a string")?),
                TokenKind::Number => MetaValue::Number(self.number("a number")?),
                TokenKind::Minus => {
                    self.bump();
                    MetaValue::Number(match self.number("a number")? {
                        Number::Int(value) => Number::Int(-value),
                        Number::Float(value) => Number::Float(-value),
                    })
                }
                _ if self.eat_word("true") => MetaValue::Bool(true),
                _ if self.eat_word("false") => MetaValue::Bool(false),
                _ => return Err(self.expected("a string, a number, `true` or `false`")),
            };
            meta.push((name, value));
            if self.token_at(1).kind != TokenKind::Assign {
                return Ok(meta);
            }
        }
    }

    fn scope(&mut self) -> Parsed<Scope> {
        self.offer(self.token(), &["entry", "page", "log"]);
        let scope = match self.text() {
            "entry" => Scope::Entry,
            "page" => Scope::Page,
            "log" => Scope::Log,
            _ => return Err(self.expected("`entry`, `page` or `log`")),
        };
        self.bump();
        Ok(scope)
    }

    fn selects(&mut self) -> Parsed<Vec<Select>> {
        let mut selects = Vec::new();
        loop {
            let name = self.name("a set name")?;
            self.expect(TokenKind::Assign, "`=`")?;
            let predicate = self.expr()?;
            selects.push(Select { name, predicate });
            if self.kind() != TokenKind::Name || self.at_word("condition") {
                return Ok(selects);
            }
            if self.token_at(1).kind != TokenKind::Assign {
                return Err(self.after_expr("another set or `condition:`"));
            }
        }
    }

    // Patterns.

    fn patterns(&mut self) -> Parsed<Vec<Pattern>> {
        let mut patterns = Vec::new();
        loop {
            if self.kind() != TokenKind::PatternId {
                return Err(self.expected("a pattern such as `$name = \"text\"`"));
            }
            let name = self.sigil_name();
            self.expect(TokenKind::Assign, "`=`")?;
            let token = self.token();
            let kind = match token.kind {
                TokenKind::Str => PatternKind::Text(self.string("text")?),
                TokenKind::Regex => {
                    self.bump();
                    PatternKind::Regex(literal::regex(self.text_of(token), token.span))
                }
                TokenKind::Hex => {
                    self.bump();
                    PatternKind::Hex(literal::hex(self.text_of(token), token.span)?, token.span)
                }
                _ => return Err(self.expected("text, a regular expression or a byte pattern")),
            };
            let mut modifiers = Vec::new();
            while let Some(modifier) = self.modifier()? {
                modifiers.push(modifier);
            }
            let mut targets = Vec::new();
            if self.eat_word("in") {
                targets.push(self.path()?);
                while self.eat(TokenKind::Comma) {
                    targets.push(self.path()?);
                }
            }
            patterns.push(Pattern {
                name,
                kind,
                modifiers,
                targets,
            });
            if self.kind() != TokenKind::PatternId {
                // Both are looked for, so that both are suggested.
                let ended = self.at_word("select") | self.at_word("condition");
                if ended || self.at_cut() {
                    return Ok(patterns);
                }
                return Err(self.expected("a modifier, `in`, another pattern or the next section"));
            }
        }
    }

    fn modifier(&mut self) -> Parsed<Option<(Modifier, Span)>> {
        let token = self.token();
        if token.kind != TokenKind::Name {
            return Ok(None);
        }
        self.offer(token, MODIFIERS);
        let modifier = match self.text() {
            "nocase" => Modifier::Nocase,
            "fullword" => Modifier::Fullword,
            "wide" => Modifier::Wide,
            "ascii" => Modifier::Ascii,
            "base64" => Modifier::Base64,
            "base64url" => Modifier::Base64Url,
            "urlenc" => Modifier::Urlenc,
            "hexenc" => Modifier::Hexenc,
            "private" => Modifier::Private,
            "redact" => Modifier::Redact,
            "xor" => {
                self.bump();
                let (low, high) = if self.eat(TokenKind::LParen) {
                    let low = self.xor_key()?;
                    self.expect(TokenKind::Minus, "`-`")?;
                    let high = self.xor_key()?;
                    self.expect(TokenKind::RParen, "`)`")?;
                    (low, high)
                } else {
                    (0, 0xff)
                };
                let span = token.span.to(self.previous_span());
                if low > high {
                    return Err(Diagnostic::error(span, "the xor range is reversed"));
                }
                return Ok(Some((Modifier::Xor(low, high), span)));
            }
            _ => return Ok(None),
        };
        self.bump();
        Ok(Some((modifier, token.span)))
    }

    fn xor_key(&mut self) -> Parsed<u8> {
        let span = self.token().span;
        match self.number("a byte such as `0x1f`")? {
            Number::Int(value) => u8::try_from(value).ok(),
            Number::Float(_) => None,
        }
        .ok_or_else(|| Diagnostic::error(span, "an xor key is between 0x00 and 0xff"))
    }

    // Expressions, from loosest to tightest binding.

    fn expr(&mut self) -> Parsed<Expr> {
        self.nested(|parser| parser.chain("or", Self::and_expr, ExprKind::Or))
    }

    fn and_expr(&mut self) -> Parsed<Expr> {
        self.chain("and", Self::not_expr, ExprKind::And)
    }

    fn chain(
        &mut self,
        word: &'static str,
        operand: fn(&mut Self) -> Parsed<Expr>,
        build: fn(Vec<Expr>) -> ExprKind,
    ) -> Parsed<Expr> {
        let first = operand(self)?;
        if !self.at_word(word) {
            return Ok(first);
        }
        let start = first.span;
        let mut operands = vec![first];
        while self.eat_word(word) {
            operands.push(operand(self)?);
        }
        Ok(self.finish(start, build(operands)))
    }

    fn finish(&self, start: Span, kind: ExprKind) -> Expr {
        Expr {
            kind,
            span: start.to(self.previous_span()),
        }
    }

    fn not_expr(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        let build = if self.eat_word("not") {
            ExprKind::Not
        } else if self.eat_word("defined") {
            ExprKind::Defined
        } else {
            return self.comparison();
        };
        let operand = self.nested(Self::not_expr)?;
        Ok(self.finish(start, build(Box::new(operand))))
    }

    fn compare_op(&self) -> Option<CompareOp> {
        Some(match self.kind() {
            TokenKind::EqEq => CompareOp::Eq,
            TokenKind::NotEq => CompareOp::Ne,
            TokenKind::Lt => CompareOp::Lt,
            TokenKind::Le => CompareOp::Le,
            TokenKind::Gt => CompareOp::Gt,
            TokenKind::Ge => CompareOp::Ge,
            TokenKind::Name => match self.text() {
                "matches" => CompareOp::Matches,
                "contains" => CompareOp::Contains,
                "icontains" => CompareOp::IContains,
                "startswith" => CompareOp::StartsWith,
                "istartswith" => CompareOp::IStartsWith,
                "endswith" => CompareOp::EndsWith,
                "iendswith" => CompareOp::IEndsWith,
                "iequals" => CompareOp::IEquals,
                _ => return None,
            },
            _ => return None,
        })
    }

    fn comparison(&mut self) -> Parsed<Expr> {
        let left = self.sum()?;
        let start = left.span;
        self.offer(self.token(), COMPARISONS);
        let kind = if let Some(op) = self.compare_op() {
            self.bump();
            let right = self.sum()?;
            ExprKind::Compare(op, Box::new(left), Box::new(right))
        } else if self.eat_word("in") {
            ExprKind::In(Box::new(left), Box::new(self.source()?))
        } else {
            return Ok(left);
        };
        if self.compare_op().is_some() || self.is_word("in") {
            return Err(
                Diagnostic::error(self.token().span, "comparisons cannot be chained")
                    .with_help("join two comparisons with `and`"),
            );
        }
        Ok(self.finish(start, kind))
    }

    /// A list expression or a range. Both can start with `(`.
    fn source(&mut self) -> Parsed<Source> {
        if self.kind() == TokenKind::LParen && self.range_ahead() {
            self.nested(Self::range)
        } else {
            self.sum().map(Source::Expr)
        }
    }

    fn range(&mut self) -> Parsed<Source> {
        self.expect(TokenKind::LParen, "`(`")?;
        let low = self.sum()?;
        self.expect(TokenKind::DotDot, "`..`")?;
        let high = self.sum()?;
        self.expect(TokenKind::RParen, "`)`")?;
        Ok(Source::Range(low, high))
    }

    /// Whether the parentheses that open here hold a `..` of their own.
    fn range_ahead(&self) -> bool {
        let mut depth = 0_usize;
        for token in &self.tokens[self.pos..] {
            match token.kind {
                TokenKind::LParen | TokenKind::LBracket => depth += 1,
                TokenKind::RParen | TokenKind::RBracket => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return false;
                    }
                }
                TokenKind::DotDot if depth == 1 => return true,
                TokenKind::RBrace => return false,
                _ => {}
            }
        }
        false
    }

    fn sum(&mut self) -> Parsed<Expr> {
        self.arith(Self::product, |kind| match kind {
            TokenKind::Plus => Some(ArithOp::Add),
            TokenKind::Minus => Some(ArithOp::Sub),
            _ => None,
        })
    }

    fn product(&mut self) -> Parsed<Expr> {
        self.arith(Self::fallback, |kind| match kind {
            TokenKind::Star => Some(ArithOp::Mul),
            TokenKind::Backslash => Some(ArithOp::Div),
            _ => None,
        })
    }

    fn arith(
        &mut self,
        operand: fn(&mut Self) -> Parsed<Expr>,
        op: fn(TokenKind) -> Option<ArithOp>,
    ) -> Parsed<Expr> {
        let first = operand(self)?;
        let start = first.span;
        let mut rest = Vec::new();
        while let Some(op) = op(self.kind()) {
            self.bump();
            rest.push((op, operand(self)?));
        }
        if rest.is_empty() {
            return Ok(first);
        }
        Ok(self.finish(start, ExprKind::Arith(Box::new(first), rest)))
    }

    fn fallback(&mut self) -> Parsed<Expr> {
        let left = self.unary()?;
        let start = left.span;
        if !self.eat(TokenKind::Coalesce) {
            return Ok(left);
        }
        let right = self.nested(Self::fallback)?;
        Ok(self.finish(start, ExprKind::Coalesce(Box::new(left), Box::new(right))))
    }

    fn unary(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        if !self.eat(TokenKind::Minus) {
            return self.primary();
        }
        let operand = self.nested(Self::unary)?;
        Ok(self.finish(start, ExprKind::Neg(Box::new(operand))))
    }

    /// The kinds are split between small functions because this one is on the stack once
    /// per level of nesting.
    fn primary(&mut self) -> Parsed<Expr> {
        match self.kind() {
            TokenKind::LParen => self.group(),
            TokenKind::Name => self.word(),
            TokenKind::LBracket => self.list(),
            TokenKind::PatternId => self.pattern_test(),
            TokenKind::CountId => self.count(),
            TokenKind::OffsetId | TokenKind::LengthId => self.match_position(),
            _ => self.literal(),
        }
    }

    fn group(&mut self) -> Parsed<Expr> {
        let start = self.bump().span;
        let mut inner = self.expr()?;
        if !self.closes_with(TokenKind::RParen) {
            return Err(self.after_expr("`)`"));
        }
        self.bump();
        inner.span = start.to(self.previous_span());
        Ok(inner)
    }

    fn literal(&mut self) -> Parsed<Expr> {
        let token = self.token();
        let kind = match token.kind {
            TokenKind::Str => ExprKind::Str(self.string("a string")?.value),
            TokenKind::Regex => {
                self.bump();
                ExprKind::Regex(Box::new(literal::regex(self.text_of(token), token.span)))
            }
            TokenKind::Number => {
                let next = self.token_at(1).kind;
                if next == TokenKind::Percent || self.word_at(1, "of") {
                    return self.of_expr();
                }
                ExprKind::Number(self.number("a number")?)
            }
            TokenKind::PatternWild => {
                return Err(self
                    .expected("an expression")
                    .with_help("a wildcard belongs in a set, such as `any of ($a*)`"));
            }
            _ if self.at_cut() => ExprKind::Bool(false),
            _ => return Err(self.expected("an expression")),
        };
        Ok(self.finish(token.span, kind))
    }

    fn pattern_test(&mut self) -> Parsed<Expr> {
        let name = self.sigil_name();
        let start = name.span;
        let target = self.target()?;
        let at = if self.eat_word("at") {
            Some(Box::new(self.offset()?))
        } else {
            None
        };
        Ok(self.finish(start, ExprKind::Pattern { name, target, at }))
    }

    fn count(&mut self) -> Parsed<Expr> {
        let name = self.sigil_name();
        let start = name.span;
        let target = self.target()?;
        Ok(self.finish(start, ExprKind::Count { name, target }))
    }

    /// `@a[i]` or `!a[i]`
    fn match_position(&mut self) -> Parsed<Expr> {
        let is_offset = self.kind() == TokenKind::OffsetId;
        let name = self.sigil_name();
        let start = name.span;
        let index = self.match_index()?;
        let kind = if is_offset {
            ExprKind::Offset { name, index }
        } else {
            ExprKind::Length { name, index }
        };
        Ok(self.finish(start, kind))
    }

    /// An expression that starts with a name or a reserved word.
    fn word(&mut self) -> Parsed<Expr> {
        let token = self.token();
        self.offer(
            token,
            &["true", "false", "any", "all", "none", "for", "with"],
        );
        match self.text() {
            "true" | "false" => {
                self.bump();
                let value = self.text_of(token) == "true";
                Ok(self.finish(token.span, ExprKind::Bool(value)))
            }
            "any" | "all" | "none" => self.of_expr(),
            "for" => self.for_expr(),
            "with" => self.with_expr(),
            _ if self.token_at(1).kind == TokenKind::Arrow => self.sequence(),
            _ => {
                let path = Box::new(self.path()?);
                Ok(self.finish(token.span, ExprKind::Path(path)))
            }
        }
    }

    /// `in path` after a pattern, where it always names a place to search.
    fn target(&mut self) -> Parsed<Option<Box<Path>>> {
        if self.eat_word("in") {
            if self.kind() == TokenKind::LParen || self.kind() == TokenKind::LBracket {
                return Err(self.expected("a place to search").with_help(
                    "after a pattern, `in` names a place; test offsets with `$a at (0..100)`, and a count with `(#a) in ...`",
                ));
            }
            return self.path().map(|path| Some(Box::new(path)));
        }
        Ok(None)
    }

    fn offset(&mut self) -> Parsed<Source> {
        if self.kind() == TokenKind::LParen && self.range_ahead() {
            self.nested(Self::range)
        } else {
            self.unary().map(Source::Expr)
        }
    }

    fn match_index(&mut self) -> Parsed<Option<Box<Expr>>> {
        if !self.eat(TokenKind::LBracket) {
            return Ok(None);
        }
        let index = self.expr()?;
        self.expect(TokenKind::RBracket, "`]`")?;
        Ok(Some(Box::new(index)))
    }

    fn list(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        self.expect(TokenKind::LBracket, "`[`")?;
        if self.eat(TokenKind::RBracket) {
            return Ok(self.finish(start, ExprKind::List(Vec::new())));
        }
        let first = self.expr()?;
        if self.eat_word("for") {
            let var = self.name("a variable name")?;
            self.expect_word("in")?;
            let source = self.sum()?;
            let filter = if self.eat_word("where") {
                Some(Box::new(self.expr()?))
            } else {
                None
            };
            self.expect(TokenKind::RBracket, "`]`")?;
            let kind = ExprKind::Comprehension {
                value: Box::new(first),
                var,
                source: Box::new(source),
                filter,
            };
            return Ok(self.finish(start, kind));
        }
        let mut items = vec![first];
        while self.eat(TokenKind::Comma) {
            items.push(self.expr()?);
        }
        self.expect(TokenKind::RBracket, "`,` or `]`")?;
        Ok(self.finish(start, ExprKind::List(items)))
    }

    fn quantifier(&mut self) -> Parsed<Quantifier> {
        if self.kind() == TokenKind::Number {
            let token = self.token();
            let value = self.number("a number")?;
            let percent = self.eat(TokenKind::Percent);
            return match value {
                Number::Int(value) if percent => Ok(Quantifier::Percent(value as f64)),
                Number::Float(value) if percent => Ok(Quantifier::Percent(value)),
                Number::Int(value) => Ok(Quantifier::Count(value.unsigned_abs())),
                Number::Float(_) => Err(Diagnostic::error(token.span, "expected a whole number")),
            };
        }
        self.offer(self.token(), &["any", "all", "none"]);
        let quantifier = match self.text() {
            "any" => Quantifier::Any,
            "all" => Quantifier::All,
            "none" => Quantifier::None,
            _ => return Err(self.expected("`any`, `all`, `none`, a number or a percentage")),
        };
        self.bump();
        Ok(quantifier)
    }

    fn of_expr(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        let quantifier = self.quantifier()?;
        self.expect_word("of")?;
        let set = self.pattern_set()?;
        let target = self.target()?;
        let kind = ExprKind::Of {
            quantifier,
            set,
            target,
        };
        Ok(self.finish(start, kind))
    }

    fn pattern_set(&mut self) -> Parsed<PatternSet> {
        let token = self.token();
        if self.eat_word("them") {
            return Ok(PatternSet::Them(token.span));
        }
        self.expect(TokenKind::LParen, "`them` or `(`")?;
        let mut items = Vec::new();
        loop {
            let wildcard = match self.kind() {
                TokenKind::PatternId => false,
                TokenKind::PatternWild => true,
                _ => return Err(self.expected("a pattern")),
            };
            items.push(PatternSetItem {
                name: self.sigil_name(),
                wildcard,
            });
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.expect(TokenKind::RParen, "`,` or `)`")?;
        Ok(PatternSet::List(items))
    }

    fn for_expr(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        self.expect_word("for")?;
        let quantifier = self.quantifier()?;
        if self.eat_word("of") {
            let set = self.pattern_set()?;
            let kind = ExprKind::ForPatterns {
                quantifier,
                set,
                body: Box::new(self.body()?),
            };
            return Ok(self.finish(start, kind));
        }
        let mut vars = vec![self.name("a variable name or `of`")?];
        if self.eat(TokenKind::Comma) {
            vars.push(self.name("a variable name")?);
        }
        self.expect_word("in")?;
        let source = Box::new(self.source()?);
        let kind = ExprKind::For {
            quantifier,
            vars,
            source,
            body: Box::new(self.body()?),
        };
        Ok(self.finish(start, kind))
    }

    /// `: ( expr )`
    fn body(&mut self) -> Parsed<Expr> {
        self.expect(TokenKind::Colon, "`:`")?;
        self.expect(TokenKind::LParen, "`(`")?;
        let body = self.expr()?;
        if !self.closes_with(TokenKind::RParen) {
            return Err(self.after_expr("`)`"));
        }
        self.bump();
        Ok(body)
    }

    fn with_expr(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        self.expect_word("with")?;
        let mut bindings = Vec::new();
        loop {
            let name = self.name("a name")?;
            self.expect(TokenKind::Assign, "`=`")?;
            bindings.push((name, self.expr()?));
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        let kind = ExprKind::With {
            bindings,
            body: Box::new(self.body()?),
        };
        Ok(self.finish(start, kind))
    }

    fn sequence(&mut self) -> Parsed<Expr> {
        let start = self.token().span;
        let mut steps = vec![self.name("a set name")?];
        while self.eat(TokenKind::Arrow) {
            steps.push(self.name("a set name")?);
        }
        let within = if self.eat_word("within") {
            Some(Box::new(self.sum()?))
        } else {
            None
        };
        let kind = ExprKind::Sequence { steps, within };
        Ok(self.finish(start, kind))
    }

    fn path(&mut self) -> Parsed<Path> {
        // These three are both reserved words and the names of built-in values.
        let builtin = ["entry", "page", "log"]
            .iter()
            .any(|word| self.is_word(word));
        let head = if builtin {
            let token = self.bump();
            Name {
                text: self.text_of(token).to_owned(),
                span: token.span,
            }
        } else {
            self.name("a name")?
        };
        let args = self.args()?;
        let mut steps = Vec::new();
        loop {
            if self.eat(TokenKind::Dot) {
                // Reserved words are ordinary names here.
                let token = self.expect(TokenKind::Name, "a field name")?;
                let name = Name {
                    text: self.text_of(token).to_owned(),
                    span: token.span,
                };
                let args = self.args()?;
                steps.push(Step::Field { name, args });
            } else if self.eat(TokenKind::LBracket) {
                let index = self.expr()?;
                self.expect(TokenKind::RBracket, "`]`")?;
                steps.push(Step::Index(index));
            } else {
                break;
            }
        }
        let span = head.span.to(self.previous_span());
        Ok(Path {
            head,
            args,
            steps,
            span,
        })
    }

    fn args(&mut self) -> Parsed<Option<Vec<Expr>>> {
        if !self.eat(TokenKind::LParen) {
            return Ok(None);
        }
        let mut args = Vec::new();
        if self.eat(TokenKind::RParen) {
            return Ok(Some(args));
        }
        loop {
            args.push(self.expr()?);
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.expect(TokenKind::RParen, "`,` or `)`")?;
        Ok(Some(args))
    }

    /// The error for a token that cannot follow an expression, with help for operators
    /// other languages have.
    fn after_expr(&self, what: &str) -> Diagnostic {
        let error = self.expected(&format!("an operator or {what}"));
        match self.kind() {
            TokenKind::Regex => error.with_help("divide with `\\`, as in YARA"),
            TokenKind::Percent => error.with_help("HARK has no modulo operator"),
            TokenKind::Assign => error.with_help("compare with `==`"),
            TokenKind::Arrow => error.with_help("`->` joins sets named in `select`"),
            _ => error,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn condition(src: &str) -> Result<Expr, Vec<Diagnostic>> {
        let file = parse(FileId(0), &format!("rule t {{ condition: {src} }}"))?;
        let Some(Item::Rule(rule)) = file.items.into_iter().next() else {
            panic!("expected a rule");
        };
        Ok(rule.condition)
    }

    fn message(src: &str) -> String {
        condition(src).unwrap_err()[0].message.clone()
    }

    #[test]
    fn precedence_follows_the_operator_table() {
        // `not` is looser than `==`, `??` is tighter than `*`.
        let expr = condition("not a == b or c and d").unwrap();
        let ExprKind::Or(operands) = expr.kind else {
            panic!("expected `or`");
        };
        let ExprKind::Not(inner) = &operands[0].kind else {
            panic!("expected `not`");
        };
        assert!(matches!(inner.kind, ExprKind::Compare(CompareOp::Eq, ..)));
        assert!(matches!(operands[1].kind, ExprKind::And(_)));

        let expr = condition("a * b ?? 2 - 1").unwrap();
        let ExprKind::Arith(first, rest) = expr.kind else {
            panic!("expected a sum");
        };
        assert_eq!(rest[0].0, ArithOp::Sub);
        let ExprKind::Arith(_, rest) = first.kind else {
            panic!("expected a product");
        };
        assert!(matches!(rest[0].1.kind, ExprKind::Coalesce(..)));
    }

    #[test]
    fn parentheses_and_ranges_differ() {
        let range = condition("a in (1..2)").unwrap();
        assert!(
            matches!(range.kind, ExprKind::In(_, source) if matches!(*source, Source::Range(..)))
        );
        let group = condition("a in (b)").unwrap();
        assert!(
            matches!(group.kind, ExprKind::In(_, source) if matches!(*source, Source::Expr(_)))
        );
    }

    #[test]
    fn in_after_a_pattern_names_a_target() {
        let expr = condition("#a in request > 5").unwrap();
        let ExprKind::Compare(_, left, _) = expr.kind else {
            panic!("expected a comparison");
        };
        assert!(matches!(
            left.kind,
            ExprKind::Count {
                target: Some(_),
                ..
            }
        ));
        assert!(message("#a in [1, 2]").contains("a place to search"));
        assert!(condition("(#a) in [1, 2]").is_ok());
    }

    #[test]
    fn reserved_words_are_names_after_a_dot() {
        assert!(condition("request.queryString.all(\"id\") == []").is_ok());
        assert!(message("for any list in x : (true)").contains("reserved word"));
    }

    #[test]
    fn comparisons_do_not_chain() {
        assert!(message("a < b < c").contains("chained"));
        assert!(message("a in b == c").contains("chained"));
    }

    #[test]
    fn nesting_is_limited_but_chains_are_not() {
        let deep = |n: usize| format!("{}true{}", "(".repeat(n), ")".repeat(n));
        assert!(condition(&deep(MAX_NESTING - 1)).is_ok());
        assert!(message(&deep(MAX_NESTING)).contains("nests"));
        assert!(message(&"not ".repeat(10_000)).contains("nests"));
        assert!(condition(&format!("a{}", " + 1".repeat(50_000))).is_ok());
        assert!(condition(&format!("a{}", " or a".repeat(50_000))).is_ok());
    }

    #[test]
    fn errors_in_several_rules_are_all_reported() {
        let src = "rule a { condition: } rule b { condition: true } rule c { condition: 1 + }";
        assert_eq!(parse(FileId(0), src).unwrap_err().len(), 2);
    }

    #[test]
    fn sections_have_an_order() {
        let src = "rule a { patterns: $a = \"x\" meta: b = 1 condition: $a }";
        assert!(parse(FileId(0), src).is_err());
        let src = "rule a { strings: $a = \"x\" condition: $a }";
        let errors = parse(FileId(0), src).unwrap_err();
        assert!(errors[0].help.as_ref().unwrap().contains("patterns"));
    }

    /// Parses `src` with the cursor at the `|`, where it puts a name.
    fn partial(src: &str) -> Partial {
        let cursor = src.find('|').unwrap();
        parse_partly(FileId(0), &src.replace('|', "x_"), Some(cursor))
    }

    #[test]
    fn unfinished_rules_are_parsed_up_to_the_cursor() {
        for src in [
            "rule a { condition: |",
            "rule a { condition: request.|\nrule b { condition: true }",
            "rule a { condition: for any c in response.cookies : ( c.|",
            "rule a { condition: for any c in | }",
            "rule a { condition: with t = jwt(|",
            "rule a { condition: with t = 1 : ( in_domain(t, [| }",
            "rule a { condition: [e.| for e in entries]",
            "rule a { condition: x in (1..| }",
            "rule a { condition: x[| }",
            "rule a { condition: not | }",
            "rule a { condition: | request.method == \"GET\" }",
            "rule a { patterns: $a = \"b\" in | }",
            "rule a { patterns: $a = \"b\" in request.url, | condition: $a }",
            "rule a { scope: log select: s = | }",
            "rule a { scope: log select: s = | condition: true }",
            "const A = |",
            "external list A = [|",
            "rule broken { rule a { condition: | }",
            "rule broken { condition: \"abc\n } rule a { condition: | }",
            "rule a { condition: | } rule broken { condition: \"abc\n }",
        ] {
            let items = partial(src).file.items;
            assert!(!items.is_empty(), "{src}");
        }
    }

    #[test]
    fn words_that_fit_at_the_cursor_are_found() {
        for (src, some, none) in [
            (
                "|",
                vec!["rule", "private", "const"],
                vec!["condition", "and"],
            ),
            ("private |", vec!["rule", "global"], vec!["const"]),
            ("external |", vec!["string", "list"], vec!["rule"]),
            (
                "rule a { |",
                vec!["meta", "scope", "condition"],
                vec!["rule", "and"],
            ),
            (
                "rule a { scope: |",
                vec!["entry", "page", "log"],
                vec!["condition"],
            ),
            (
                "rule a { scope: log | }",
                vec!["patterns", "select"],
                vec!["meta", "scope"],
            ),
            (
                "rule a { patterns: $a = \"b\" | condition: $a }",
                vec!["nocase", "xor", "redact", "in", "condition"],
                vec!["and", "meta"],
            ),
            (
                "rule a { condition: | }",
                vec!["not", "defined", "for", "any", "with", "true"],
                vec!["and", "matches", "page"],
            ),
            (
                "rule a { condition: request.method | }",
                vec!["matches", "iequals", "in", "and", "or"],
                vec!["not", "for"],
            ),
            (
                "rule a { condition: a == b | }",
                vec!["and", "or"],
                vec!["in", "matches"],
            ),
            (
                "rule a { condition: $a | }",
                vec!["in", "at", "and"],
                vec!["not"],
            ),
            ("rule a { condition: any | }", vec!["of"], vec!["and"]),
            ("rule a { condition: any of | }", vec!["them"], vec!["of"]),
            (
                "rule a { condition: for any c | }",
                vec!["in"],
                vec!["of", "and"],
            ),
            (
                "rule a { condition: [e for e in x | ]",
                vec!["where"],
                vec!["for"],
            ),
            (
                "rule a { condition: s -> t | }",
                vec!["within", "and"],
                vec![],
            ),
            (
                "rule a { condition: request.| }",
                vec![],
                vec!["and", "not"],
            ),
        ] {
            let words = partial(src).words;
            assert!(
                some.iter().all(|word| words.contains(word)),
                "{src}: {words:?}"
            );
            assert!(
                !none.iter().any(|word| words.contains(word)),
                "{src}: {words:?}"
            );
        }
    }
}
