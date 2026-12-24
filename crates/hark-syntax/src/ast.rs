//! The syntax tree the parser produces.
//!
//! Operator chains are flat lists rather than nested pairs, so the depth of a tree is
//! bounded by the parser's nesting limit however long an expression is.

use std::fmt;

use crate::span::Span;

/// A parsed rule file.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct File {
    /// Declarations and rules, in source order.
    pub items: Vec<Item>,
}

/// A top-level item.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// `include "file.hark"`
    Include(StrLit),

    /// `import "name"`
    Import(StrLit),

    /// `const NAME = value`
    Const(Const),

    /// `external type NAME = default`
    External(External),

    /// A rule.
    Rule(Box<Rule>),
}

/// A name and where it was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Name {
    /// The name. For a pattern, without its sigil.
    pub text: String,

    /// Where it is.
    pub span: Span,
}

/// A string literal with its escapes resolved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StrLit {
    /// The bytes of the string. `\xNN` escapes can make these invalid UTF-8.
    pub value: Vec<u8>,

    /// Where it is.
    pub span: Span,
}

/// A named constant.
#[derive(Debug, Clone, PartialEq)]
pub struct Const {
    /// The constant's name.
    pub name: Name,

    /// Its value.
    pub value: Expr,
}

/// The type of an external value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExternalType {
    /// `string`
    String,

    /// `number`
    Number,

    /// `bool`
    Bool,

    /// `list`
    List,
}

impl fmt::Display for ExternalType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::String => "string",
            Self::Number => "number",
            Self::Bool => "bool",
            Self::List => "list",
        })
    }
}

/// A value the host supplies.
#[derive(Debug, Clone, PartialEq)]
pub struct External {
    /// The declared type.
    pub ty: ExternalType,

    /// The value's name.
    pub name: Name,

    /// The value used when the host supplies none.
    pub default: Option<Expr>,
}

/// How often a rule's condition runs, and what it can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Scope {
    /// Once per entry.
    #[default]
    Entry,

    /// Once per page.
    Page,

    /// Once per file.
    Log,
}

impl fmt::Display for Scope {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Entry => "entry",
            Self::Page => "page",
            Self::Log => "log",
        })
    }
}

/// A rule.
#[derive(Debug, Clone, PartialEq)]
pub struct Rule {
    /// Whether the rule is hidden from the report.
    pub private: bool,

    /// Whether the rule gates every other rule of its scope.
    pub global: bool,

    /// The rule's name.
    pub name: Name,

    /// The rule's tags.
    pub tags: Vec<Name>,

    /// Facts copied to the report.
    pub meta: Vec<(Name, MetaValue)>,

    /// The rule's scope.
    pub scope: Scope,

    /// Pattern definitions.
    pub patterns: Vec<Pattern>,

    /// Named entry sets.
    pub selects: Vec<Select>,

    /// The condition.
    pub condition: Expr,
}

/// A value in a `meta` section.
#[derive(Debug, Clone, PartialEq)]
pub enum MetaValue {
    /// A string.
    String(StrLit),

    /// A number.
    Number(Number),

    /// A boolean.
    Bool(bool),
}

/// A numeric value.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Number {
    /// A 64-bit integer.
    Int(i64),

    /// A double.
    Float(f64),
}

/// A named set of entries.
#[derive(Debug, Clone, PartialEq)]
pub struct Select {
    /// The set's name.
    pub name: Name,

    /// The test an entry has to pass to be in it.
    pub predicate: Expr,
}

/// A pattern definition.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern {
    /// The pattern's name, empty for an anonymous pattern.
    pub name: Name,

    /// What to search for.
    pub kind: PatternKind,

    /// Modifiers, in source order.
    pub modifiers: Vec<(Modifier, Span)>,

    /// Where to search. Empty means the default for the kind.
    pub targets: Vec<Path>,
}

/// What a pattern searches for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternKind {
    /// Exact text.
    Text(StrLit),

    /// A regular expression.
    Regex(Regex),

    /// A byte pattern.
    Hex(Vec<HexNode>, Span),
}

/// A regular expression literal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Regex {
    /// The expression, without slashes and with `\/` unescaped.
    pub source: String,

    /// The `i` flag: ignore ASCII case.
    pub ignore_case: bool,

    /// The `s` flag: `.` matches a newline.
    pub dot_all: bool,

    /// The `m` flag: `^` and `$` match at line breaks.
    pub multi_line: bool,

    /// Where it is.
    pub span: Span,
}

/// One element of a byte pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HexNode {
    /// A byte, where only the bits in `mask` count.
    Byte {
        /// The bits to match.
        value: u8,

        /// The bits that count.
        mask: u8,

        /// Whether to match every byte but this one.
        negated: bool,
    },

    /// Between `min` and `max` bytes of anything.
    Jump {
        /// The fewest bytes.
        min: u32,

        /// The most bytes.
        max: u32,
    },

    /// Any one of several sequences.
    Alternatives(Vec<Vec<Self>>),
}

/// A pattern modifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modifier {
    /// Ignores ASCII case.
    Nocase,

    /// No ASCII letter or digit directly before or after.
    Fullword,

    /// UTF-16LE.
    Wide,

    /// With `wide`, the plain form too.
    Ascii,

    /// Combined by exclusive or with one byte from an inclusive range.
    Xor(u8, u8),

    /// Inside Base64 data.
    Base64,

    /// Inside URL-safe Base64 data.
    Base64Url,

    /// Percent-encoded.
    Urlenc,

    /// Written as hexadecimal digits.
    Hexenc,

    /// Left out of the report.
    Private,

    /// Reported as a hash.
    Redact,
}

impl fmt::Display for Modifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Nocase => "nocase",
            Self::Fullword => "fullword",
            Self::Wide => "wide",
            Self::Ascii => "ascii",
            Self::Xor(..) => "xor",
            Self::Base64 => "base64",
            Self::Base64Url => "base64url",
            Self::Urlenc => "urlenc",
            Self::Hexenc => "hexenc",
            Self::Private => "private",
            Self::Redact => "redact",
        })
    }
}

/// An expression and where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct Expr {
    /// What the expression is.
    pub kind: ExprKind,

    /// Where it is.
    pub span: Span,
}

/// The kinds of expression.
#[derive(Debug, Clone, PartialEq)]
pub enum ExprKind {
    /// A string literal.
    Str(Vec<u8>),

    /// A number literal.
    Number(Number),

    /// `true` or `false`.
    Bool(bool),

    /// A regular expression literal.
    Regex(Box<Regex>),

    /// A name with lookups and calls.
    Path(Box<Path>),

    /// `$a`, with an optional place and offset.
    Pattern {
        /// The pattern, empty for the current one.
        name: Name,

        /// Where to search instead of the pattern's own targets.
        target: Option<Box<Path>>,

        /// Where a match has to start.
        at: Option<Box<Source>>,
    },

    /// `#a`
    Count {
        /// The pattern, empty for the current one.
        name: Name,

        /// Where to search instead of the pattern's own targets.
        target: Option<Box<Path>>,
    },

    /// `@a`, `@a[i]`
    Offset {
        /// The pattern, empty for the current one.
        name: Name,

        /// Which match, counting from 1.
        index: Option<Box<Expr>>,
    },

    /// `!a`, `!a[i]`
    Length {
        /// The pattern, empty for the current one.
        name: Name,

        /// Which match, counting from 1.
        index: Option<Box<Expr>>,
    },

    /// `2 of ($a, $b*)`
    Of {
        /// How many patterns have to match.
        quantifier: Quantifier,

        /// The patterns.
        set: PatternSet,

        /// Where to search instead of the patterns' own targets.
        target: Option<Box<Path>>,
    },

    /// `for any of ($a, $b*) : (...)`
    ForPatterns {
        /// How many patterns have to pass.
        quantifier: Quantifier,

        /// The patterns.
        set: PatternSet,

        /// The test.
        body: Box<Expr>,
    },

    /// `for any x in xs : (...)`
    For {
        /// How many items have to pass.
        quantifier: Quantifier,

        /// One variable, or a key and a value.
        vars: Vec<Name>,

        /// What to loop over.
        source: Box<Source>,

        /// The test.
        body: Box<Expr>,
    },

    /// `a -> b within 5s`
    Sequence {
        /// The sets, in order.
        steps: Vec<Name>,

        /// The longest time from first to last.
        within: Option<Box<Expr>>,
    },

    /// `with x = y : (...)`
    With {
        /// The names and their values.
        bindings: Vec<(Name, Expr)>,

        /// The expression that uses them.
        body: Box<Expr>,
    },

    /// `[a, b]`
    List(Vec<Expr>),

    /// `[value for var in source where filter]`
    Comprehension {
        /// The value for each item.
        value: Box<Expr>,

        /// The loop variable.
        var: Name,

        /// The list to loop over.
        source: Box<Expr>,

        /// The test an item has to pass.
        filter: Option<Box<Expr>>,
    },

    /// `not a`
    Not(Box<Expr>),

    /// `defined a`
    Defined(Box<Expr>),

    /// `-a`
    Neg(Box<Expr>),

    /// `a and b and c`
    And(Vec<Expr>),

    /// `a or b or c`
    Or(Vec<Expr>),

    /// `a ?? b`
    Coalesce(Box<Expr>, Box<Expr>),

    /// `a + b - c`, or `a * b \ c`, from left to right.
    Arith(Box<Expr>, Vec<(ArithOp, Expr)>),

    /// `a < b`
    Compare(CompareOp, Box<Expr>, Box<Expr>),

    /// `a in b`
    In(Box<Expr>, Box<Source>),
}

/// Something to loop over or test membership in.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// A list, or one value.
    Expr(Expr),

    /// An inclusive range.
    Range(Expr, Expr),
}

/// An arithmetic operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ArithOp {
    /// `+`
    Add,

    /// `-`
    Sub,

    /// `*`
    Mul,

    /// `\`
    Div,
}

/// A comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum CompareOp {
    /// `==`
    Eq,

    /// `!=`
    Ne,

    /// `<`
    Lt,

    /// `<=`
    Le,

    /// `>`
    Gt,

    /// `>=`
    Ge,

    /// `matches`
    Matches,

    /// `contains`
    Contains,

    /// `icontains`
    IContains,

    /// `startswith`
    StartsWith,

    /// `istartswith`
    IStartsWith,

    /// `endswith`
    EndsWith,

    /// `iendswith`
    IEndsWith,

    /// `iequals`
    IEquals,
}

impl fmt::Display for CompareOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Eq => "==",
            Self::Ne => "!=",
            Self::Lt => "<",
            Self::Le => "<=",
            Self::Gt => ">",
            Self::Ge => ">=",
            Self::Matches => "matches",
            Self::Contains => "contains",
            Self::IContains => "icontains",
            Self::StartsWith => "startswith",
            Self::IStartsWith => "istartswith",
            Self::EndsWith => "endswith",
            Self::IEndsWith => "iendswith",
            Self::IEquals => "iequals",
        })
    }
}

/// How many items have to pass.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Quantifier {
    /// At least one.
    Any,

    /// Every one, and there has to be one.
    All,

    /// Not one.
    None,

    /// At least this many.
    Count(u64),

    /// At least this share, in percent.
    Percent(f64),
}

/// The patterns an `of` ranges over.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PatternSet {
    /// `them`: every pattern of the rule.
    Them(Span),

    /// A list of names and wildcards.
    List(Vec<PatternSetItem>),
}

/// One item of a pattern set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PatternSetItem {
    /// The name, or the prefix before `*`.
    pub name: Name,

    /// Whether it was written with `*`.
    pub wildcard: bool,
}

/// A name followed by lookups and calls.
#[derive(Debug, Clone, PartialEq)]
pub struct Path {
    /// The first name.
    pub head: Name,

    /// Arguments, when the first name is called.
    pub args: Option<Vec<Expr>>,

    /// What follows.
    pub steps: Vec<Step>,

    /// The whole path.
    pub span: Span,
}

/// One lookup in a path.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// `.name`, or `.name(args)`
    Field {
        /// The name after the dot.
        name: Name,

        /// Arguments, when it is called.
        args: Option<Vec<Expr>>,
    },

    /// `[index]`
    Index(Expr),
}
