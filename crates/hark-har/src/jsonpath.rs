//! [RFC 9535](https://www.rfc-editor.org/rfc/rfc9535) `JSONPath`.
//!
//! Written here rather than taken from a crate so that a query can be stopped: one with
//! several `..` can take far longer than the document is large.

use std::cmp::Ordering;

use regex::Regex;

use crate::json::Json;

/// The deepest that filters may nest.
const MAX_NESTING: usize = 32;

/// The largest integer RFC 9535 allows, which is the largest a double holds exactly.
const MAX_INT: i64 = (1 << 53) - 1;

/// A parsed query.
#[derive(Debug, Clone)]
pub struct JsonPath {
    segments: Vec<Segment>,
}

/// A query was stopped because it used up its budget.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("the JSONPath query visited too many nodes")]
pub struct BudgetExhausted;

#[derive(Debug, Clone)]
struct Segment {
    descendants: bool,
    selectors: Vec<Selector>,
}

#[derive(Debug, Clone)]
enum Selector {
    Name(String),
    Wildcard,
    Index(i64),
    Slice(Option<i64>, Option<i64>, i64),
    Filter(Logical),
}

#[derive(Debug, Clone)]
enum Logical {
    Or(Vec<Self>),
    And(Vec<Self>),
    Not(Box<Self>),
    Compare(CompareOp, Operand, Operand),
    Exists(Query),
    Regex {
        whole: bool,
        text: Operand,
        pattern: Operand,
    },
}

/// A query inside a filter.
#[derive(Debug, Clone)]
struct Query {
    from_root: bool,
    path: JsonPath,
}

/// Something with at most one value.
#[derive(Debug, Clone)]
enum Operand {
    Literal(Json),
    Query(Query),
    Length(Box<Self>),
    Count(Query),
    Value(Query),
}

#[derive(Debug, Clone, Copy)]
enum CompareOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

impl JsonPath {
    /// Parses a query. Returns `None` if it is not well-formed and well-typed.
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        let mut parser = Parser {
            text,
            pos: 0,
            depth: 0,
        };
        if !parser.eat("$") {
            return None;
        }
        let path = parser.segments()?;
        (parser.pos == text.len()).then_some(path)
    }

    /// The values that match in `root`, in document order. `budget` goes down by one for
    /// every node visited.
    ///
    /// # Errors
    ///
    /// Returns an error when `budget` reaches zero.
    pub fn query(&self, root: &Json, budget: &mut u64) -> Result<Vec<Json>, BudgetExhausted> {
        Run { root, budget }.path(self, root)
    }

    /// Whether the query can match at most one node.
    fn is_singular(&self) -> bool {
        self.segments.iter().all(|segment| {
            !segment.descendants
                && matches!(
                    segment.selectors.as_slice(),
                    [Selector::Name(_) | Selector::Index(_)]
                )
        })
    }
}

struct Parser<'a> {
    text: &'a str,
    pos: usize,
    depth: usize,
}

impl Parser<'_> {
    fn rest(&self) -> &str {
        &self.text[self.pos..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().chars().next()
    }

    fn eat(&mut self, token: &str) -> bool {
        let found = self.rest().starts_with(token);
        if found {
            self.pos += token.len();
        }
        found
    }

    fn expect(&mut self, token: &str) -> Option<()> {
        self.eat(token).then_some(())
    }

    fn blank(&mut self) {
        let rest = self.rest();
        let trimmed = rest.trim_start_matches([' ', '\t', '\n', '\r']);
        self.pos += rest.len() - trimmed.len();
    }

    fn segments(&mut self) -> Option<JsonPath> {
        let mut segments = Vec::new();
        loop {
            let before = self.pos;
            self.blank();
            let descendants = self.eat("..");
            let dotted = descendants || self.eat(".");
            let selectors = if self.peek() == Some('[') && (descendants || !dotted) {
                self.pos += 1;
                self.bracketed()?
            } else if dotted {
                vec![self.shorthand()?]
            } else {
                // Blanks belong to the path only when a segment follows them.
                self.pos = before;
                return Some(JsonPath { segments });
            };
            segments.push(Segment {
                descendants,
                selectors,
            });
        }
    }

    fn shorthand(&mut self) -> Option<Selector> {
        if self.eat("*") {
            return Some(Selector::Wildcard);
        }
        let is_first = |c: char| c.is_ascii_alphabetic() || c == '_' || !c.is_ascii();
        if !self.peek().is_some_and(is_first) {
            return None;
        }
        self.word(|c| is_first(c) || c.is_ascii_digit())
            .map(Selector::Name)
    }

    fn word(&mut self, accept: impl Fn(char) -> bool) -> Option<String> {
        let rest = self.rest();
        let len = rest.find(|c| !accept(c)).unwrap_or(rest.len());
        let word = rest[..len].to_owned();
        self.pos += len;
        (len > 0).then_some(word)
    }

    fn bracketed(&mut self) -> Option<Vec<Selector>> {
        let mut selectors = Vec::new();
        loop {
            self.blank();
            selectors.push(self.selector()?);
            self.blank();
            if self.eat("]") {
                return Some(selectors);
            }
            self.expect(",")?;
        }
    }

    fn selector(&mut self) -> Option<Selector> {
        match self.peek()? {
            '\'' | '"' => self.string().map(Selector::Name),
            '*' => {
                self.pos += 1;
                Some(Selector::Wildcard)
            }
            '?' => {
                self.pos += 1;
                self.blank();
                self.or().map(Selector::Filter)
            }
            _ => self.index_or_slice(),
        }
    }

    fn index_or_slice(&mut self) -> Option<Selector> {
        let start = self.optional_int()?;
        let before = self.pos;
        self.blank();
        if !self.eat(":") {
            self.pos = before;
            return start.map(Selector::Index);
        }
        self.blank();
        let end = self.optional_int()?;
        self.blank();
        let mut step = None;
        if self.eat(":") {
            self.blank();
            step = self.optional_int()?;
        }
        Some(Selector::Slice(start, end, step.unwrap_or(1)))
    }

    /// `Some(None)` when no integer is here, `None` when a malformed one is.
    #[expect(clippy::option_option, reason = "absent and malformed differ")]
    fn optional_int(&mut self) -> Option<Option<i64>> {
        if self.peek().is_some_and(|c| c == '-' || c.is_ascii_digit()) {
            self.int().map(Some)
        } else {
            Some(None)
        }
    }

    fn int(&mut self) -> Option<i64> {
        let negative = self.eat("-");
        let digits = self.word(|c| c.is_ascii_digit())?;
        if digits.starts_with('0') && (digits.len() > 1 || negative) {
            return None;
        }
        let value = digits
            .parse::<i64>()
            .ok()
            .filter(|&value| value <= MAX_INT)?;
        Some(if negative { -value } else { value })
    }

    fn string(&mut self) -> Option<String> {
        let quote = self.peek()?;
        self.pos += 1;
        let mut out = String::new();
        loop {
            let c = self.peek()?;
            self.pos += c.len_utf8();
            match c {
                c if c == quote => return Some(out),
                '\\' => {
                    let escape = self.peek()?;
                    self.pos += escape.len_utf8();
                    out.push(match escape {
                        'b' => '\u{8}',
                        'f' => '\u{c}',
                        'n' => '\n',
                        'r' => '\r',
                        't' => '\t',
                        '/' | '\\' => escape,
                        'u' => self.unicode_escape()?,
                        c if c == quote => c,
                        _ => return None,
                    });
                }
                '\0'..='\u{1f}' => return None,
                c => out.push(c),
            }
        }
    }

    fn unicode_escape(&mut self) -> Option<char> {
        let unit = self.hex4()?;
        if !(0xD800..=0xDBFF).contains(&unit) {
            return char::from_u32(unit);
        }
        self.expect("\\u")?;
        let low = self.hex4()?;
        if !(0xDC00..=0xDFFF).contains(&low) {
            return None;
        }
        char::from_u32(0x10000 + ((unit - 0xD800) << 10) + (low - 0xDC00))
    }

    fn hex4(&mut self) -> Option<u32> {
        let digits = self.rest().get(..4)?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(digits, 16).ok()?;
        self.pos += 4;
        Some(value)
    }

    // Filters.

    fn or(&mut self) -> Option<Logical> {
        if self.depth == MAX_NESTING {
            return None;
        }
        self.depth += 1;
        let result = self.chain("||", Self::and, Logical::Or);
        self.depth -= 1;
        result
    }

    fn and(&mut self) -> Option<Logical> {
        self.chain("&&", Self::basic, Logical::And)
    }

    fn chain(
        &mut self,
        token: &str,
        operand: fn(&mut Self) -> Option<Logical>,
        build: fn(Vec<Logical>) -> Logical,
    ) -> Option<Logical> {
        let mut operands = vec![operand(self)?];
        loop {
            let before = self.pos;
            self.blank();
            if !self.eat(token) {
                self.pos = before;
                break;
            }
            self.blank();
            operands.push(operand(self)?);
        }
        if operands.len() == 1 {
            operands.pop()
        } else {
            Some(build(operands))
        }
    }

    fn basic(&mut self) -> Option<Logical> {
        let negated = self.eat("!");
        if negated {
            self.blank();
        }
        let inner = if self.eat("(") {
            self.blank();
            let inner = self.or()?;
            self.blank();
            self.expect(")")?;
            inner
        } else {
            self.test_or_comparison(negated)?
        };
        Some(if negated {
            Logical::Not(Box::new(inner))
        } else {
            inner
        })
    }

    fn test_or_comparison(&mut self, negated: bool) -> Option<Logical> {
        for (name, whole) in [("match(", true), ("search(", false)] {
            if self.eat(name) {
                self.blank();
                let text = self.value_argument()?;
                self.blank();
                self.expect(",")?;
                self.blank();
                let pattern = self.value_argument()?;
                self.blank();
                self.expect(")")?;
                return Some(Logical::Regex {
                    whole,
                    text,
                    pattern,
                });
            }
        }
        let left = self.operand()?;
        let before = self.pos;
        self.blank();
        let op = [
            ("==", CompareOp::Eq),
            ("!=", CompareOp::Ne),
            ("<=", CompareOp::Le),
            (">=", CompareOp::Ge),
            ("<", CompareOp::Lt),
            (">", CompareOp::Gt),
        ]
        .into_iter()
        .find(|(token, _)| self.eat(token));
        let Some((_, op)) = op else {
            self.pos = before;
            // Only a query can stand alone, as a test that it matches something.
            return match left {
                Operand::Query(query) => Some(Logical::Exists(query)),
                _ => None,
            };
        };
        // `!` applies to a test or to parentheses, not to a comparison.
        if negated {
            return None;
        }
        self.blank();
        let right = self.operand()?;
        (is_single(&left) && is_single(&right)).then_some(Logical::Compare(op, left, right))
    }

    fn value_argument(&mut self) -> Option<Operand> {
        self.operand().filter(is_single)
    }

    fn operand(&mut self) -> Option<Operand> {
        if self.depth == MAX_NESTING {
            return None;
        }
        self.depth += 1;
        let result = self.operand_inner();
        self.depth -= 1;
        result
    }

    fn operand_inner(&mut self) -> Option<Operand> {
        let first = self.peek()?;
        match first {
            '@' | '$' => self.query().map(Operand::Query),
            '\'' | '"' => {
                let text = self.string()?;
                Some(Operand::Literal(Json::from(text.as_str())))
            }
            '-' | '0'..='9' => self.number().map(Operand::Literal),
            _ => {
                let word = self.word(|c| c.is_ascii_alphanumeric() || c == '_')?;
                match word.as_str() {
                    "true" => return Some(Operand::Literal(Json::Bool(true))),
                    "false" => return Some(Operand::Literal(Json::Bool(false))),
                    "null" => return Some(Operand::Literal(Json::Null)),
                    _ => {}
                }
                self.expect("(")?;
                self.blank();
                let operand = match word.as_str() {
                    "length" => Operand::Length(Box::new(self.value_argument()?)),
                    "count" => Operand::Count(self.query()?),
                    "value" => Operand::Value(self.query()?),
                    _ => return None,
                };
                self.blank();
                self.expect(")")?;
                Some(operand)
            }
        }
    }

    fn query(&mut self) -> Option<Query> {
        let from_root = self.eat("$");
        if !from_root {
            self.expect("@")?;
        }
        Some(Query {
            from_root,
            path: self.segments()?,
        })
    }

    fn number(&mut self) -> Option<Json> {
        let start = self.pos;
        self.eat("-");
        let digits = self.word(|c| c.is_ascii_digit())?;
        if digits.starts_with('0') && digits.len() > 1 {
            return None;
        }
        if self.eat(".") {
            self.word(|c| c.is_ascii_digit())?;
        }
        if self.eat("e") || self.eat("E") {
            if !self.eat("-") {
                self.eat("+");
            }
            self.word(|c| c.is_ascii_digit())?;
        }
        let text = &self.text[start..self.pos];
        match text.parse::<i64>() {
            Ok(value) => Some(Json::Int(value)),
            Err(_) => text.parse::<f64>().ok().map(Json::Float),
        }
    }
}

/// Whether an operand has at most one value, as comparisons and most functions need.
fn is_single(operand: &Operand) -> bool {
    match operand {
        Operand::Query(query) => query.path.is_singular(),
        _ => true,
    }
}

struct Run<'a> {
    root: &'a Json,
    budget: &'a mut u64,
}

type Outcome<T> = Result<T, BudgetExhausted>;

impl Run<'_> {
    fn visit(&mut self) -> Outcome<()> {
        *self.budget = self.budget.checked_sub(1).ok_or(BudgetExhausted)?;
        Ok(())
    }

    fn path(&mut self, path: &JsonPath, start: &Json) -> Outcome<Vec<Json>> {
        let mut nodes = vec![start.clone()];
        for segment in &path.segments {
            let mut next = Vec::new();
            for node in &nodes {
                self.segment(segment, node, &mut next)?;
            }
            nodes = next;
        }
        Ok(nodes)
    }

    fn segment(&mut self, segment: &Segment, node: &Json, out: &mut Vec<Json>) -> Outcome<()> {
        self.visit()?;
        for selector in &segment.selectors {
            self.select(selector, node, out)?;
        }
        if segment.descendants {
            for child in children(node) {
                self.segment(segment, child, out)?;
            }
        }
        Ok(())
    }

    fn select(&mut self, selector: &Selector, node: &Json, out: &mut Vec<Json>) -> Outcome<()> {
        match selector {
            Selector::Name(name) => {
                let found = node.as_object().and_then(|map| map.get(name.as_str()));
                out.extend(found.cloned());
            }
            Selector::Wildcard => {
                for child in children(node) {
                    self.visit()?;
                    out.push(child.clone());
                }
            }
            Selector::Index(index) => {
                let found = node
                    .as_array()
                    .and_then(|items| items.get(position(*index, items.len())?));
                out.extend(found.cloned());
            }
            Selector::Slice(start, end, step) => {
                if let Some(items) = node.as_array() {
                    for at in slice(*start, *end, *step, items.len()) {
                        self.visit()?;
                        out.push(items[at].clone());
                    }
                }
            }
            Selector::Filter(filter) => {
                for child in children(node) {
                    self.visit()?;
                    if self.test(filter, child)? {
                        out.push(child.clone());
                    }
                }
            }
        }
        Ok(())
    }

    fn test(&mut self, logical: &Logical, current: &Json) -> Outcome<bool> {
        match logical {
            Logical::Or(operands) => {
                for operand in operands {
                    if self.test(operand, current)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            Logical::And(operands) => {
                for operand in operands {
                    if !self.test(operand, current)? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            Logical::Not(inner) => self.test(inner, current).map(|result| !result),
            Logical::Exists(query) => Ok(!self.nodes(query, current)?.is_empty()),
            Logical::Compare(op, left, right) => {
                let left = self.value(left, current)?;
                let right = self.value(right, current)?;
                Ok(compare(*op, left.as_ref(), right.as_ref()))
            }
            Logical::Regex {
                whole,
                text,
                pattern,
            } => {
                let text = self.value(text, current)?;
                let pattern = self.value(pattern, current)?;
                let as_str = |json: &Option<Json>| {
                    let text = json.as_ref()?.as_str()?;
                    String::from_utf8(text.to_vec()).ok()
                };
                let (Some(text), Some(pattern)) = (as_str(&text), as_str(&pattern)) else {
                    return Ok(false);
                };
                let pattern = if *whole {
                    format!("^(?:{pattern})$")
                } else {
                    pattern
                };
                Ok(Regex::new(&pattern).is_ok_and(|regex| regex.is_match(&text)))
            }
        }
    }

    fn nodes(&mut self, query: &Query, current: &Json) -> Outcome<Vec<Json>> {
        let root = self.root;
        self.path(&query.path, if query.from_root { root } else { current })
    }

    fn value(&mut self, operand: &Operand, current: &Json) -> Outcome<Option<Json>> {
        Ok(match operand {
            Operand::Literal(json) => Some(json.clone()),
            Operand::Query(query) => self.nodes(query, current)?.pop(),
            Operand::Length(inner) => match self.value(inner, current)? {
                Some(Json::Str(text)) => {
                    let text = String::from_utf8_lossy(&text);
                    Some(count(text.chars().count()))
                }
                Some(Json::Array(items)) => Some(count(items.len())),
                Some(Json::Object(map)) => Some(count(map.len())),
                _ => None,
            },
            Operand::Count(query) => Some(count(self.nodes(query, current)?.len())),
            Operand::Value(query) => {
                let mut nodes = self.nodes(query, current)?;
                if nodes.len() == 1 { nodes.pop() } else { None }
            }
        })
    }
}

fn count(len: usize) -> Json {
    Json::Int(i64::try_from(len).unwrap_or(i64::MAX))
}

fn children(node: &Json) -> Box<dyn Iterator<Item = &Json> + '_> {
    match node {
        Json::Array(items) => Box::new(items.iter()),
        Json::Object(map) => Box::new(map.values()),
        _ => Box::new(std::iter::empty()),
    }
}

fn position(index: i64, len: usize) -> Option<usize> {
    if index < 0 {
        len.checked_sub(usize::try_from(index.unsigned_abs()).ok()?)
    } else {
        usize::try_from(index).ok()
    }
}

/// The positions a slice covers. See RFC 9535, section 2.3.4.2.
fn slice(start: Option<i64>, end: Option<i64>, step: i64, len: usize) -> Vec<usize> {
    let len = i64::try_from(len).unwrap_or(i64::MAX);
    let normalize = |index: i64| if index < 0 { len + index } else { index };
    let mut out = Vec::new();
    if step > 0 {
        let mut at = normalize(start.unwrap_or(0)).clamp(0, len);
        let upper = normalize(end.unwrap_or(len)).clamp(0, len);
        while at < upper {
            out.extend(usize::try_from(at));
            at = at.saturating_add(step);
        }
    } else if step < 0 {
        let mut at = normalize(start.unwrap_or(len - 1)).clamp(-1, len - 1);
        let lower = end.map_or(-1, |end| normalize(end).clamp(-1, len - 1));
        while at > lower {
            out.extend(usize::try_from(at));
            at = at.saturating_add(step);
        }
    }
    out
}

fn compare(op: CompareOp, left: Option<&Json>, right: Option<&Json>) -> bool {
    let equal = left == right;
    let order = || match (left?, right?) {
        (Json::Str(a), Json::Str(b)) => Some(a.cmp(b)),
        (a, b) => a.as_f64()?.partial_cmp(&b.as_f64()?),
    };
    match op {
        CompareOp::Eq => equal,
        CompareOp::Ne => !equal,
        CompareOp::Lt => order() == Some(Ordering::Less),
        CompareOp::Le => equal || order() == Some(Ordering::Less),
        CompareOp::Gt => order() == Some(Ordering::Greater),
        CompareOp::Ge => equal || order() == Some(Ordering::Greater),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    const STORE: &str = r#"{"store": {"book": [
        {"category": "reference", "author": "Nigel Rees", "price": 8.95},
        {"category": "fiction", "author": "Evelyn Waugh", "price": 12.99},
        {"category": "fiction", "author": "Herman Melville", "isbn": "0-553", "price": 8.99}
    ], "bicycle": {"color": "red", "price": 399}}}"#;

    fn run(document: &str, path: &str) -> Vec<Json> {
        let root = parse(document.as_bytes(), 64).unwrap();
        let path = JsonPath::parse(path).unwrap_or_else(|| panic!("bad path {path}"));
        path.query(&root, &mut 100_000).unwrap()
    }

    fn check(document: &str, path: &str, want: &str) {
        let want = parse(want.as_bytes(), 64).unwrap();
        assert_eq!(run(document, path), **want.as_array().unwrap(), "{path}");
    }

    #[test]
    fn segments_and_selectors() {
        check(STORE, "$.store.bicycle.color", r#"["red"]"#);
        check(
            STORE,
            "$['store']['bicycle']['color', 'price']",
            r#"["red", 399]"#,
        );
        check(STORE, "$..price", "[8.95, 12.99, 8.99, 399]");
        check(STORE, "$.store.book[-1].isbn", r#"["0-553"]"#);
        check(STORE, "$ .store\n.book[0, 1].price", "[8.95, 12.99]");
        check("[0, 1, 2, 3, 4, 5]", "$[1:5:2]", "[1, 3]");
        check("[0, 1, 2, 3, 4, 5]", "$[::-2]", "[5, 3, 1]");
        check("[0, 1, 2]", "$[-2:]", "[1, 2]");
        check("[0, 1, 2]", "$[5]", "[]");
        check("[0, 1, 2]", "$[0:2:0]", "[]");
        check("[[1], [2, [3]]]", "$..[0]", "[[1], 1, 2, 3]");
        check(r#"{"é": 1, "a'b": 2}"#, r#"$["\u00e9", 'a\'b']"#, "[1, 2]");
        check("null", "$", "[null]");
    }

    #[test]
    fn filters() {
        check(STORE, "$.store.book[?@.price < 10].price", "[8.95, 8.99]");
        check(STORE, "$..book[?@.isbn].price", "[8.99]");
        check(STORE, "$..book[?!@.isbn && @.price > 10].price", "[12.99]");
        check(
            STORE,
            "$..book[?(@.price==8.95 || @['price'] == 8.99)].price",
            "[8.95, 8.99]",
        );
        check(STORE, "$..book[?match(@.author, 'H.*')].price", "[8.99]");
        check(
            STORE,
            "$..book[?search(@.author, 'el')].price",
            "[8.95, 12.99, 8.99]",
        );
        check(STORE, "$..book[?length(@.author) == 10].price", "[8.95]");
        check(STORE, "$.store[?count(@.*) == 3][0].price", "[8.95]");
        check(STORE, "$.store[?value(@..color) == 'red'].price", "[399]");
        check(STORE, "$..book[?@.price < $.store.bicycle.price][0]", "[]");
        // Two missing values are equal, and `null` is a value.
        check("[{}, {\"a\": null}]", "$[?@.a == @.b]", "[{}]");
        check("[{}, {\"a\": null}]", "$[?@.a == null]", "[{\"a\": null}]");
    }

    #[test]
    fn malformed_queries_are_rejected() {
        for bad in [
            "",
            "a",
            " $",
            "$ ",
            "$.",
            "$..",
            "$[",
            "$[]",
            "$[01]",
            "$[-0]",
            "$[9007199254740992]",
            "$.[0]",
            "$. a",
            "$.1",
            "$['a]",
            "$['\\x']",
            "$[?@.a = 1]",
            "$[?1]",
            "$[?true]",
            "$[?@.* == 1]",
            "$[?length(@.*) == 1]",
            "$[?length(@.a)]",
            "$[?count(1) == 1]",
            "$[?match(@.a, 'b') == true]",
            "$[?!@.a == 1]",
            "$[?nope(@.a)]",
        ] {
            assert!(JsonPath::parse(bad).is_none(), "{bad}");
        }
        let deep = format!("$[?{}@.a{}]", "(".repeat(1_000_000), ")".repeat(1_000_000));
        assert!(JsonPath::parse(&deep).is_none());
        let deep = "$[?@".repeat(100_000);
        assert!(JsonPath::parse(&deep).is_none());
    }

    #[test]
    fn a_query_stops_when_its_budget_is_spent() {
        let document = format!("{}{}", "[".repeat(60), "]".repeat(60));
        let root = parse(document.as_bytes(), 64).unwrap();
        let path = JsonPath::parse("$..*..*..*..*..*..*").unwrap();
        assert_eq!(path.query(&root, &mut 100_000), Err(BudgetExhausted));
    }
}
