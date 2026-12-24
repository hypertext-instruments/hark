//! The checked form of a set of rules, which the engine runs.
//!
//! Names are gone: rules, sets, constants and patterns are positions in lists, and local
//! variables are positions on a stack.

use std::sync::Arc;

use hark_har::Text;
use hark_har::schema::{BodyPart, Field, NamedKind, TimePart, UrlPart};
pub use hark_syntax::ast::{ArithOp, CompareOp, ExternalType, Quantifier, Scope};
use regex::bytes::Regex;

use crate::builtins::Function;
use crate::pattern::Matcher;

/// A set of compiled rules.
#[derive(Debug, Clone, Default)]
pub struct Program {
    /// The rules, in source order.
    pub rules: Vec<Rule>,

    /// The values of constants. One can refer only to those before it.
    pub constants: Vec<Expr>,

    /// The values the host supplies.
    pub externals: Vec<External>,

    /// The expressions used with `matches` and `extract()`.
    pub regexes: Vec<Regex>,

    /// The places that patterns search.
    pub targets: Vec<Target>,

    /// The host functions that rules call, by extension and name.
    pub extension_functions: Vec<(String, String)>,
}

/// A value the host supplies.
#[derive(Debug, Clone)]
pub struct External {
    /// The name rules use.
    pub name: String,

    /// The type the value has to have.
    pub ty: ExternalType,

    /// The value when the host supplies none.
    pub default: Option<Expr>,
}

/// A compiled rule.
#[derive(Debug, Clone)]
pub struct Rule {
    /// The rule's name.
    pub name: String,

    /// Whether the rule is hidden from the report.
    pub private: bool,

    /// Whether the rule gates every other rule of its scope.
    pub global: bool,

    /// The rule's tags.
    pub tags: Vec<String>,

    /// Facts copied to the report.
    pub meta: Vec<(String, MetaValue)>,

    /// The rule's scope.
    pub scope: Scope,

    /// The rule's patterns.
    pub patterns: Vec<Pattern>,

    /// The predicates of the rule's sets.
    pub selects: Vec<Expr>,

    /// The condition.
    pub condition: Expr,

    /// How deeply the rule's loops nest.
    pub loop_nesting: usize,
}

/// A value in a rule's `meta` section.
#[derive(Debug, Clone, PartialEq)]
pub enum MetaValue {
    /// A string. Bytes that are not UTF-8 have been replaced.
    String(String),

    /// An integer.
    Int(i64),

    /// A double.
    Float(f64),

    /// A boolean.
    Bool(bool),
}

/// A compiled pattern.
#[derive(Debug, Clone)]
pub struct Pattern {
    /// The name, with its `$`.
    pub name: String,

    /// Finds the pattern.
    pub matcher: Matcher,

    /// Whether matches are left out of the report.
    pub private: bool,

    /// Whether matches are reported as hashes.
    pub redact: bool,

    /// Positions in [`Program::targets`].
    pub targets: Vec<usize>,
}

/// A place to search that depends only on the entry.
#[derive(Debug, Clone)]
pub struct Target {
    /// The value to search. Its only root is [`Expr::CurrentEntry`].
    pub value: Expr,

    /// How to search it.
    pub shape: Shape,

    /// The path as the rule wrote it, which reports use.
    pub path: Arc<str>,
}

/// How a value is divided into buffers to search.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// The whole entry.
    Entry,

    /// The URL, headers and body.
    Request,

    /// The status text, headers and body.
    Response,

    /// One buffer: the string itself.
    String,

    /// One buffer for each string in the list.
    Strings,

    /// One buffer for each item, holding its name and value.
    Items(NamedKind),

    /// One buffer for the value of each item with this name.
    Values(NamedKind, Text),

    /// One buffer for the `data` of each WebSocket message.
    Messages,
}

/// Where a condition searches for a pattern.
#[derive(Debug, Clone)]
pub enum Place {
    /// A position in [`Program::targets`], in the entry the expression gives.
    Target(Box<Expr>, usize),

    /// Any other value.
    Value(Box<Expr>, Shape),
}

/// A reference to a pattern of the same rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PatternRef {
    /// A position in [`Rule::patterns`].
    Index(usize),

    /// The pattern of the innermost [`Expr::ForPatterns`].
    Current,
}

/// Something to loop over or test membership in.
#[derive(Debug, Clone)]
pub enum Source {
    /// A list.
    List(Box<Expr>),

    /// An inclusive range.
    Range(Box<Expr>, Box<Expr>),
}

/// An expression.
#[derive(Debug, Clone)]
pub enum Expr {
    /// `true` or `false`
    Bool(bool),

    /// An integer.
    Int(i64),

    /// A double.
    Float(f64),

    /// A string.
    String(Text),

    /// A position in [`Program::constants`].
    Constant(usize),

    /// A position in [`Program::externals`].
    External(usize),

    /// A position on the stack of local variables.
    Local(usize),

    /// A position in [`Rule::selects`].
    Select(usize),

    /// The entry the condition or predicate is running on.
    CurrentEntry,

    /// The page the condition is running on.
    CurrentPage,

    /// The log.
    Log,

    /// The entries of the page the condition is running on.
    PageEntries,

    /// Every entry of the file.
    AllEntries,

    /// Every page of the file.
    Pages,

    /// A field that the schema lists.
    Field(Box<Self>, &'static Field),

    /// A vendor field of an object, or a member of a dynamic value.
    Member(Box<Self>, Arc<str>),

    /// A part of a URL.
    UrlPart(Box<Self>, UrlPart),

    /// A part of a time.
    TimePart(Box<Self>, TimePart),

    /// A structured view of a body.
    BodyPart(Box<Self>, BodyPart),

    /// `list[index]`, or `named["name"]`
    Index(Box<Self>, Box<Self>),

    /// `named.has("name")`
    Has(Box<Self>, Box<Self>),

    /// `named.all("name")`
    All(Box<Self>, Box<Self>),

    /// A call of a built-in function.
    Call(Function, Vec<Self>),

    /// `extract(string, regex, group)`, with a position in [`Program::regexes`].
    Extract(Box<Self>, usize, Box<Self>),

    /// A call of a host function, by position in [`Program::extension_functions`].
    CallExtension(usize, Vec<Self>),

    /// Whether another rule matches the current entry, the current page or the log,
    /// whichever that rule's scope is.
    Rule(usize),

    /// Whether another rule matches the entry or page that the expression gives.
    RuleOf(usize, Box<Self>),

    /// `[a, b]`
    List(Vec<Self>),

    /// `[value for item in source where filter]`. The item is a new local.
    Comprehension {
        /// The value for each item.
        value: Box<Self>,

        /// The list to loop over.
        source: Box<Self>,

        /// The test an item has to pass.
        filter: Option<Box<Self>>,
    },

    /// `not a`
    Not(Box<Self>),

    /// `defined a`
    Defined(Box<Self>),

    /// `-a`
    Neg(Box<Self>),

    /// `a and b`
    And(Vec<Self>),

    /// `a or b`
    Or(Vec<Self>),

    /// `a ?? b`
    Coalesce(Box<Self>, Box<Self>),

    /// Arithmetic, from left to right.
    Arith(Box<Self>, Vec<(ArithOp, Self)>),

    /// Any comparison but `matches`.
    Compare(CompareOp, Box<Self>, Box<Self>),

    /// `a matches /re/`, with a position in [`Program::regexes`].
    Matches(Box<Self>, usize),

    /// `a in b`
    In(Box<Self>, Source),

    /// `$a`
    Pattern {
        /// The pattern.
        pattern: PatternRef,

        /// Where to search instead of the pattern's own targets.
        place: Option<Place>,

        /// Where a match has to start. One offset is a range of one.
        at: Option<Box<(Self, Option<Self>)>>,
    },

    /// `#a`
    Count {
        /// The pattern.
        pattern: PatternRef,

        /// Where to search instead of the pattern's own targets.
        place: Option<Place>,
    },

    /// `@a[index]`
    Offset(PatternRef, Option<Box<Self>>),

    /// `!a[index]`
    Length(PatternRef, Option<Box<Self>>),

    /// `any of ($a, $b)`
    Of {
        /// How many patterns have to match.
        quantifier: Quantifier,

        /// Positions in [`Rule::patterns`].
        patterns: Vec<usize>,

        /// Where to search instead of the patterns' own targets.
        place: Option<Place>,
    },

    /// `for any of ($a, $b) : (body)`
    ForPatterns {
        /// How many patterns have to pass.
        quantifier: Quantifier,

        /// Positions in [`Rule::patterns`].
        patterns: Vec<usize>,

        /// The test.
        body: Box<Self>,
    },

    /// `for any item in source : (body)`. The item is a new local, after the key if there
    /// is one.
    For {
        /// How many items have to pass.
        quantifier: Quantifier,

        /// Whether the loop also names each item's key.
        keyed: bool,

        /// What to loop over.
        source: Source,

        /// The test.
        body: Box<Self>,
    },

    /// `a -> b within limit`
    Sequence {
        /// Lists of entries, in order.
        steps: Vec<Self>,

        /// The longest time from first to last, in milliseconds.
        within: Option<Box<Self>>,
    },

    /// `with a = x, b = y : (body)`. Each value is a new local.
    With(Vec<Self>, Box<Self>),
}
