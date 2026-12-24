//! Evaluates expressions.
//!
//! Each kind of expression has its own function, because `eval` is on the stack once per
//! level of nesting.

use std::cmp::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use hark_compiler::builtins::Function;
use hark_compiler::program::{
    ArithOp, CompareOp, Expr, Pattern, PatternRef, Place, Quantifier, Rule, Scope, Source,
};
use hark_har::Text;
use hark_har::body::{base64_decode, mime_essence};
use hark_har::json::{self, Json, JsonError};
use hark_har::jsonpath::JsonPath;
use hark_har::schema::{
    self, BODY_PARTS, BodyPart, Derived, Field, FieldType, ObjectKind, Source as FieldSource,
    TIME_PARTS, TimePart, URL_PARTS, UrlPart,
};
use hark_har::time::Time;
use hark_har::url::{Url, percent_decode};
use md5::Md5;
use memchr::memmem;
use sha1::Sha1;
use sha2::{Digest, Sha256};

use crate::evidence::Evidence;
use crate::functions::{convert, extract, hex, measure, test};
use crate::limits::Limit;
use crate::scan::Scan;
use crate::search::{Buffers, Hit, find, is_named};
use crate::sequence::{Moment, first_chain};
use crate::value::{Body, Object, Value};

/// The bytes of text that count as one step to read.
const READ_PER_STEP: usize = 1024;

/// The bytes of text that count as one step to write.
const WRITE_PER_STEP: usize = 16;

type Eval<T> = Result<T, Limit>;

/// The evaluation of one rule on one item.
pub(crate) struct Run<'s, 'a> {
    scan: &'s mut Scan<'a>,
    rule: usize,
    patterns: &'a [Pattern],
    selects: &'a [Expr],

    /// The current entry. In a page or log rule, only a set's predicate has one.
    entry: Option<usize>,

    page: Option<usize>,
    locals: Vec<Value>,

    /// The patterns of the enclosing `for .. of` loops, innermost last.
    current_patterns: Vec<usize>,

    /// The sets evaluated so far.
    sets: Vec<Option<Value>>,

    steps: u64,
    evidence: Evidence,
}

impl<'s, 'a> Run<'s, 'a> {
    /// Prepares to evaluate something that is not part of a rule.
    pub(crate) fn new(scan: &'s mut Scan<'a>) -> Self {
        let steps = scan.limits.steps;
        Self {
            scan,
            rule: 0,
            patterns: &[],
            selects: &[],
            entry: None,
            page: None,
            locals: Vec::new(),
            current_patterns: Vec::new(),
            sets: Vec::new(),
            steps,
            evidence: Evidence::default(),
        }
    }

    /// Prepares to evaluate a rule on an entry, on a page, or on the log.
    pub(crate) fn of_rule(
        scan: &'s mut Scan<'a>,
        index: usize,
        rule: &'a Rule,
        item: usize,
    ) -> Self {
        Self {
            rule: index,
            patterns: &rule.patterns,
            selects: &rule.selects,
            entry: (rule.scope == Scope::Entry).then_some(item),
            page: (rule.scope == Scope::Page).then_some(item),
            sets: vec![None; rule.selects.len()],
            ..Self::new(scan)
        }
    }

    /// Makes an entry the current one.
    pub(crate) const fn on_entry(mut self, entry: usize) -> Self {
        self.entry = Some(entry);
        self
    }

    /// Whether a condition holds, and the entries that made it.
    pub(crate) fn condition(mut self, condition: &'a Expr) -> Eval<(bool, Vec<usize>)> {
        let holds = self.test(condition)?;
        Ok((holds, self.evidence.into_entries()))
    }

    // Costs.

    fn spend(&mut self, steps: usize) -> Eval<()> {
        let steps = u64::try_from(steps).unwrap_or(u64::MAX);
        self.steps = self.steps.checked_sub(steps).ok_or(Limit::Steps)?;
        Ok(())
    }

    fn read(&mut self, text: &[u8]) -> Eval<()> {
        self.spend(text.len() / READ_PER_STEP)
    }

    /// Pays for text about to be written.
    fn write(&mut self, len: usize) -> Eval<()> {
        self.spend(len / WRITE_PER_STEP)
    }

    // Expressions.

    pub(crate) fn eval(&mut self, expr: &'a Expr) -> Eval<Value> {
        self.spend(1)?;
        match expr {
            Expr::Bool(value) => Ok(Value::Bool(*value)),
            Expr::Int(value) => Ok(Value::Int(*value)),
            Expr::Float(value) => Ok(Value::Float(*value)),
            Expr::String(text) => Ok(Value::String(Arc::clone(text))),
            Expr::Constant(index) => self.scan.constants[*index].clone(),
            Expr::External(index) => self.scan.externals[*index].clone(),
            Expr::Local(index) => Ok(self.locals[*index].clone()),
            Expr::Select(index) => self.select(*index),
            Expr::CurrentEntry => Ok(self.entry.map_or(Value::Undefined, |e| self.scan.entry(e))),
            Expr::CurrentPage => Ok(self.page.map_or(Value::Undefined, |p| self.scan.page(p))),
            Expr::Log => Ok(Value::Object(Object {
                kind: ObjectKind::Log,
                owner: 0,
                map: Arc::clone(self.scan.har.log()),
            })),
            Expr::PageEntries => Ok(match self.page {
                Some(page) => self.scan.page_entries(page),
                None => Value::Undefined,
            }),
            Expr::AllEntries => Ok(self.scan.entries.clone()),
            Expr::Pages => Ok(self.scan.pages.clone()),
            Expr::Field(object, field) => match self.eval(object)? {
                Value::Object(object) => self.field(&object, field),
                _ => Ok(Value::Undefined),
            },
            Expr::Member(object, name) => {
                let object = self.eval(object)?;
                self.member(&object, name)
            }
            Expr::UrlPart(url, part) => {
                let url = self.eval(url)?;
                Ok(url
                    .as_text()
                    .map_or(Value::Undefined, |url| url_part(url, *part)))
            }
            Expr::TimePart(time, part) => Ok(match self.eval(time)? {
                Value::Time(time) => time_part(time, *part),
                _ => Value::Undefined,
            }),
            Expr::BodyPart(body, part) => match self.eval(body)? {
                Value::Body(body) => self.body_part(&body, *part),
                _ => Ok(Value::Undefined),
            },
            Expr::Index(list, index) => {
                let list = self.eval(list)?;
                let index = self.eval(index)?;
                self.index(&list, &index)
            }
            Expr::Has(list, name) => {
                self.named_items(list, name, |items| Value::Bool(items.next().is_some()))
            }
            Expr::All(list, name) => self.named_items(list, name, |items| {
                Value::list(items.filter_map(item_value).collect())
            }),
            Expr::Call(function, args) => self.call(*function, args),
            Expr::Extract(text, regex, group) => self.extract(text, *regex, group),
            Expr::CallExtension(function, args) => {
                let args = self.eval_all(args)?;
                if args.iter().any(Value::is_undefined) {
                    return Ok(Value::Undefined);
                }
                Ok((self.scan.functions[*function])(&args))
            }
            Expr::Rule(rule) => self.rule(*rule, None),
            Expr::RuleOf(rule, item) => self.rule(*rule, Some(item)),
            Expr::List(items) => self.eval_all(items).map(Value::list),
            Expr::Comprehension {
                value,
                source,
                filter,
            } => self.comprehension(value, source, filter.as_deref()),
            Expr::Not(inner) => {
                self.evidence.mute();
                let value = self.eval(inner)?;
                self.evidence.unmute();
                Ok(value.as_bool().map(|value| !value).into())
            }
            Expr::Defined(inner) => Ok(Value::Bool(!self.eval(inner)?.is_undefined())),
            Expr::Neg(inner) => Ok(match self.eval(inner)? {
                Value::Int(value) if value != i64::MIN => Value::Int(-value),
                value => value.as_f64().map(|value| -value).into(),
            }),
            Expr::And(operands) => self.and(operands),
            Expr::Or(operands) => self.or(operands),
            Expr::Coalesce(left, right) => {
                let mark = self.evidence.mark();
                let value = self.eval(left)?;
                if !value.is_undefined() {
                    return Ok(value);
                }
                self.evidence.undo(mark);
                self.eval(right)
            }
            Expr::Arith(first, rest) => self.arith(first, rest),
            Expr::Compare(op, left, right) => {
                let left = self.eval(left)?;
                let right = self.eval(right)?;
                self.compare(*op, &left, &right)
            }
            Expr::Matches(text, regex) => {
                let value = self.eval(text)?;
                let Some(text) = value.as_text() else {
                    return Ok(Value::Undefined);
                };
                self.read(text)?;
                Ok(Value::Bool(
                    self.scan.program.regexes[*regex].is_match(text),
                ))
            }
            Expr::In(item, source) => self.membership(item, source),
            Expr::Pattern { pattern, place, at } => {
                self.pattern_test(*pattern, place.as_ref(), at.as_deref())
            }
            Expr::Count { pattern, place } => {
                let pattern = self.pattern(*pattern);
                Ok(self.hits(pattern, place.as_ref())?.len().into())
            }
            Expr::Offset(pattern, index) => {
                let hit = self.nth_hit(*pattern, index.as_deref())?;
                Ok(hit.map(|hit| hit.start).into())
            }
            Expr::Length(pattern, index) => {
                let hit = self.nth_hit(*pattern, index.as_deref())?;
                Ok(hit.map(|hit| hit.len).into())
            }
            Expr::Of {
                quantifier,
                patterns,
                place,
            } => self.quantify(*quantifier, patterns.len(), |run, at| {
                Ok(!run.hits(patterns[at], place.as_ref())?.is_empty())
            }),
            Expr::ForPatterns {
                quantifier,
                patterns,
                body,
            } => self.quantify(*quantifier, patterns.len(), |run, at| {
                run.current_patterns.push(patterns[at]);
                let passed = run.test(body);
                run.current_patterns.pop();
                passed
            }),
            Expr::For {
                quantifier,
                keyed,
                source,
                body,
            } => self.for_loop(*quantifier, *keyed, source, body),
            Expr::Sequence { steps, within } => self.sequence(steps, within.as_deref()),
            Expr::With(values, body) => {
                let outer = self.locals.len();
                for value in values {
                    let value = self.eval(value)?;
                    self.locals.push(value);
                }
                let result = self.eval(body)?;
                self.locals.truncate(outer);
                Ok(result)
            }
        }
    }

    fn eval_all(&mut self, exprs: &'a [Expr]) -> Eval<Vec<Value>> {
        exprs.iter().map(|expr| self.eval(expr)).collect()
    }

    /// Whether an expression is true. What supports it is forgotten if not.
    fn test(&mut self, expr: &'a Expr) -> Eval<bool> {
        let mark = self.evidence.mark();
        let holds = self.eval(expr)?.as_bool() == Some(true);
        if !holds {
            self.evidence.undo(mark);
        }
        Ok(holds)
    }

    /// `undefined and X` is false, so this is never undefined.
    fn and(&mut self, operands: &'a [Expr]) -> Eval<Value> {
        let mark = self.evidence.mark();
        for operand in operands {
            if !self.test(operand)? {
                self.evidence.undo(mark);
                return Ok(Value::Bool(false));
            }
        }
        Ok(Value::Bool(true))
    }

    /// `undefined or X` is `X`, so this is undefined only if every operand is.
    fn or(&mut self, operands: &'a [Expr]) -> Eval<Value> {
        let mut result = Value::Undefined;
        for operand in operands {
            let mark = self.evidence.mark();
            match self.eval(operand)?.as_bool() {
                Some(true) => return Ok(Value::Bool(true)),
                Some(false) => result = Value::Bool(false),
                None => {}
            }
            self.evidence.undo(mark);
        }
        Ok(result)
    }

    fn arith(&mut self, first: &'a Expr, rest: &'a [(ArithOp, Expr)]) -> Eval<Value> {
        let mut left = self.eval(first)?;
        for (op, right) in rest {
            let right = self.eval(right)?;
            left = self.arith_step(*op, &left, &right)?;
        }
        Ok(left)
    }

    fn arith_step(&mut self, op: ArithOp, left: &Value, right: &Value) -> Eval<Value> {
        if let (ArithOp::Add, Some(a), Some(b)) = (op, left.as_text(), right.as_text()) {
            self.write(a.len() + b.len())?;
            return Ok([&a[..], &b[..]].concat().into());
        }
        Ok(match (op, left, right) {
            (ArithOp::Sub, Value::Time(a), Value::Time(b)) => a.since(*b).into(),
            (ArithOp::Add, Value::Time(time), ms) | (ArithOp::Add, ms, Value::Time(time)) => {
                shifted(*time, ms.as_f64())
            }
            (ArithOp::Sub, Value::Time(time), ms) => shifted(*time, ms.as_f64().map(|ms| -ms)),
            _ => number_arith(op, left, right).unwrap_or(Value::Undefined),
        })
    }

    fn compare(&mut self, op: CompareOp, left: &Value, right: &Value) -> Eval<Value> {
        let order = |accept: fn(Ordering) -> bool| left.order(right).map(accept);
        let result = match op {
            CompareOp::Eq => left.equals(right),
            CompareOp::Ne => left.equals(right).map(|equal| !equal),
            CompareOp::Lt => order(Ordering::is_lt),
            CompareOp::Le => order(Ordering::is_le),
            CompareOp::Gt => order(Ordering::is_gt),
            CompareOp::Ge => order(Ordering::is_ge),
            _ => {
                let (Some(left), Some(right)) = (left.as_text(), right.as_text()) else {
                    return Ok(Value::Undefined);
                };
                self.read(left)?;
                self.read(right)?;
                Some(compare_text(op, left, right))
            }
        };
        Ok(result.into())
    }

    fn membership(&mut self, item: &'a Expr, source: &'a Source) -> Eval<Value> {
        let item = self.eval(item)?;
        match source {
            Source::Range(low, high) => {
                let low = self.eval(low)?;
                let high = self.eval(high)?;
                let (Some(low), Some(high)) = (item.order(&low), item.order(&high)) else {
                    return Ok(Value::Undefined);
                };
                Ok(Value::Bool(low.is_ge() && high.is_le()))
            }
            Source::List(list) => {
                let list = self.eval(list)?;
                let (false, Some(len)) = (item.is_undefined(), list.list_len()) else {
                    return Ok(Value::Undefined);
                };
                self.spend(len)?;
                // Items that cannot be compared are not equal: `undefined or false` is false.
                let found = (0..len)
                    .filter_map(|at| list.list_item(at))
                    .any(|other| item.equals(&other) == Some(true));
                Ok(Value::Bool(found))
            }
        }
    }

    // Fields.

    fn field(&self, object: &Object, field: &Field) -> Eval<Value> {
        let har = self.scan.har;
        let stored = object.map.get(field.name);
        let derived = match field.source {
            FieldSource::Derived(derived) => derived,
            FieldSource::Stored => return Ok(stored_field(stored, field.ty, object.owner)),
            FieldSource::Size => return Ok(size_field(stored)),
            FieldSource::NonEmpty => {
                return Ok(match stored.and_then(Json::as_str) {
                    Some(text) if !text.is_empty() => Value::String(Arc::clone(text)),
                    _ => Value::Undefined,
                });
            }
        };
        let owner = object.owner;
        let entry = || &har.entries()[owner];
        Ok(match derived {
            Derived::Index => owner.into(),
            Derived::Page => entry().page.map_or(Value::Undefined, |p| self.scan.page(p)),
            Derived::EndedDateTime => match (entry().started, size_field(object.map.get("time"))) {
                (Some(started), time) => shifted(started, time.as_f64()),
                _ => Value::Undefined,
            },
            Derived::IsThirdParty => entry().third_party.into(),
            Derived::RequestMime => mime(object, "postData"),
            Derived::ResponseMime => mime(object, "content"),
            Derived::RequestBody => self.body(entry().request_body.as_ref(), owner, false)?,
            Derived::ResponseBody => self.body(entry().response_body.as_ref(), owner, true)?,
            Derived::PageEntries => self.scan.page_entries(owner),
            Derived::PageDocument => {
                let document = har.pages()[owner].document;
                document.map_or(Value::Undefined, |entry| self.scan.entry(entry))
            }
            Derived::LogEntries => self.scan.entries.clone(),
            Derived::LogPages => self.scan.pages.clone(),
        })
    }

    fn body(&self, text: Option<&Text>, entry: usize, is_response: bool) -> Eval<Value> {
        match text {
            Some(text) if text.len() > self.scan.limits.body_bytes => Err(Limit::BodyBytes),
            Some(text) => Ok(Value::Body(Body {
                text: Arc::clone(text),
                entry,
                is_response,
            })),
            None => Ok(Value::Undefined),
        }
    }

    /// `value.name`, for a value whose type was not known until now.
    fn member(&mut self, value: &Value, name: &str) -> Eval<Value> {
        fn part<P: Copy>(parts: &[(&str, P, FieldType)], name: &str) -> Option<P> {
            parts.iter().find(|part| part.0 == name).map(|part| part.1)
        }
        Ok(match value {
            Value::Json(Json::Object(map)) => {
                map.get(name).map_or(Value::Undefined, Value::from_json)
            }
            Value::Object(object) => {
                if let Some(field) = schema::field(object.kind, name) {
                    return self.field(object, field);
                }
                let stored = object.map.get(name);
                if schema::vendor_is_size(object.kind, name) {
                    without_minus_one(stored)
                } else {
                    stored.map_or(Value::Undefined, Value::from_json)
                }
            }
            Value::Url(url) => {
                part(URL_PARTS, name).map_or(Value::Undefined, |part| url_part(url, part))
            }
            Value::Time(time) => {
                part(TIME_PARTS, name).map_or(Value::Undefined, |part| time_part(*time, part))
            }
            Value::Body(body) => {
                if let Some(part) = part(BODY_PARTS, name) {
                    return self.body_part(body, part);
                }
                Value::Undefined
            }
            _ => Value::Undefined,
        })
    }

    fn body_part(&mut self, body: &Body, part: BodyPart) -> Eval<Value> {
        if part == BodyPart::Json {
            return self
                .json(&Value::Body(body.clone()))
                .map(|json| json.as_ref().map_or(Value::Undefined, Value::from_json));
        }
        let entry = &self.scan.har.entries()[body.entry];
        let params = (!body.is_response)
            .then(|| {
                let request = entry.json.get("request")?.as_object()?;
                let post_data = request.get("postData")?.as_object()?;
                post_data.get("params")?.as_array()
            })
            .flatten();
        if params.is_none() {
            self.write(body.text.len())?;
        }
        Ok(body.form(params))
    }

    /// A string as JSON. Bodies are parsed once.
    fn json(&mut self, value: &Value) -> Eval<Option<Json>> {
        let Some(text) = value.as_text() else {
            return Ok(None);
        };
        let key = match value {
            Value::Body(body) => Some((body.entry, body.is_response)),
            _ => None,
        };
        if let Some(known) = key.and_then(|key| self.scan.json.get(&key)) {
            return known.clone();
        }
        self.read(text)?;
        let parsed = match json::parse(text, self.scan.limits.json_nesting) {
            Ok(json) => Ok(Some(json)),
            Err(JsonError::Invalid(_)) => Ok(None),
            Err(JsonError::TooDeep(_)) => Err(Limit::JsonNesting),
        };
        if let Some(key) = key {
            self.scan.json.insert(key, parsed.clone());
        }
        parsed
    }

    fn index(&mut self, list: &Value, index: &Value) -> Eval<Value> {
        if let Some(name) = index.as_text() {
            if let Value::Named(kind, items) = list {
                self.spend(items.len())?;
                let item = items.iter().find(|item| is_named(*kind, item, name));
                return Ok(item.and_then(item_value).into());
            }
            let name = std::str::from_utf8(name);
            return name.map_or(Ok(Value::Undefined), |name| self.member(list, name));
        }
        let (Some(index), Some(len)) = (index.as_i64(), list.list_len()) else {
            return Ok(Value::Undefined);
        };
        let position = if index < 0 {
            usize::try_from(index.unsigned_abs())
                .ok()
                .and_then(|back| len.checked_sub(back))
        } else {
            usize::try_from(index).ok()
        };
        Ok(position.and_then(|at| list.list_item(at)).into())
    }

    /// Hands the items with a given name to `finish`.
    fn named_items(
        &mut self,
        list: &'a Expr,
        name: &'a Expr,
        finish: impl FnOnce(&mut dyn Iterator<Item = &Json>) -> Value,
    ) -> Eval<Value> {
        let list = self.eval(list)?;
        let name = self.eval(name)?;
        let (Value::Named(kind, items), Some(name)) = (&list, name.as_text()) else {
            return Ok(Value::Undefined);
        };
        self.spend(items.len())?;
        let mut found = items.iter().filter(|item| is_named(*kind, item, name));
        Ok(finish(&mut found))
    }

    // Rules and sets.

    fn rule(&mut self, rule: usize, item: Option<&'a Expr>) -> Eval<Value> {
        let item = match item {
            Some(item) => match self.eval(item)? {
                Value::Object(object) => Some(object.owner),
                _ => return Ok(Value::Undefined),
            },
            None => match self.scan.program.rules[rule].scope {
                Scope::Entry => self.entry,
                Scope::Page => self.page,
                Scope::Log => Some(0),
            },
        };
        let Some(item) = item else {
            return Ok(Value::Undefined);
        };
        self.scan.rule_matches(rule, item).map(Value::Bool)
    }

    /// The entries that the rule can see, in file order.
    fn entries_in_scope(&self) -> Vec<usize> {
        self.scan
            .entries_in_scope(self.rule, self.page.unwrap_or(0))
    }

    fn select(&mut self, index: usize) -> Eval<Value> {
        if let Some(set) = &self.sets[index] {
            return Ok(set.clone());
        }
        // A predicate has its own current entry, and sees none of the variables around the
        // place where the set is used.
        let locals = std::mem::take(&mut self.locals);
        let patterns = std::mem::take(&mut self.current_patterns);
        self.evidence.mute();
        let mut set = Vec::new();
        for entry in self.entries_in_scope() {
            self.entry = Some(entry);
            if self.test(&self.selects[index])? {
                set.push(self.scan.entry(entry));
            }
        }
        self.entry = None;
        self.evidence.unmute();
        self.locals = locals;
        self.current_patterns = patterns;
        let set = Value::list(set);
        self.sets[index] = Some(set.clone());
        Ok(set)
    }

    // Loops.

    /// Tests `len` items, stopping as soon as the answer is known.
    fn quantify(
        &mut self,
        quantifier: Quantifier,
        len: usize,
        mut test: impl FnMut(&mut Self, usize) -> Eval<bool>,
    ) -> Eval<Value> {
        let needed = match quantifier {
            Quantifier::Any => 1,
            Quantifier::Count(count) => usize::try_from(count).unwrap_or(usize::MAX),
            Quantifier::Percent(_) if len == 0 => return Ok(Value::Bool(false)),
            Quantifier::Percent(percent) => (percent * len as f64 / 100.0).ceil() as usize,
            Quantifier::All | Quantifier::None => {
                let wanted = quantifier == Quantifier::All;
                let mark = self.evidence.mark();
                for at in 0..len {
                    if test(self, at)? != wanted {
                        self.evidence.undo(mark);
                        return Ok(Value::Bool(false));
                    }
                }
                return Ok(Value::Bool(len > 0 || !wanted));
            }
        };
        let mark = self.evidence.mark();
        let mut passed = 0;
        for at in 0..len {
            if passed == needed {
                break;
            }
            passed += usize::from(test(self, at)?);
        }
        if passed < needed {
            self.evidence.undo(mark);
        }
        Ok(Value::Bool(passed >= needed))
    }

    fn for_loop(
        &mut self,
        quantifier: Quantifier,
        keyed: bool,
        source: &'a Source,
        body: &'a Expr,
    ) -> Eval<Value> {
        // The entries used to build the list do not count as evidence.
        self.evidence.mute();
        let items = self.loop_items(source)?;
        self.evidence.unmute();
        let Some(items) = items else {
            return Ok(Value::Undefined);
        };
        self.quantify(quantifier, items.len(), |run, at| {
            let (key, item) = items.get(at, keyed);
            let entry = item.as_entry();
            let outer = run.locals.len();
            if keyed {
                run.locals.push(key);
            }
            run.locals.push(item);
            let passed = run.test(body)?;
            run.locals.truncate(outer);
            // With `none`, an item that passes makes the loop false, and is taken back.
            if let (true, Some(entry)) = (passed, entry) {
                run.evidence.add(entry);
            }
            Ok(passed)
        })
    }

    fn loop_items(&mut self, source: &'a Source) -> Eval<Option<Items>> {
        Ok(match source {
            Source::Range(low, high) => {
                let low = self.eval(low)?.as_i64();
                let high = self.eval(high)?.as_i64();
                low.zip(high).map(|(low, high)| Items::Range(low, high))
            }
            Source::List(list) => {
                let list = self.eval(list)?;
                let is_list = list.list_len().is_some();
                (is_list || matches!(list, Value::Json(_))).then_some(Items::Of(list))
            }
        })
    }

    fn comprehension(
        &mut self,
        value: &'a Expr,
        source: &'a Expr,
        filter: Option<&'a Expr>,
    ) -> Eval<Value> {
        self.evidence.mute();
        let source = self.eval(source)?;
        self.evidence.unmute();
        let Some(len) = source.list_len() else {
            return Ok(Value::Undefined);
        };
        let mut out = Vec::new();
        for item in (0..len).filter_map(|at| source.list_item(at)) {
            self.spend(1)?;
            let entry = item.as_entry();
            let outer = self.locals.len();
            self.locals.push(item);
            let passed = match filter {
                Some(filter) => self.test(filter)?,
                None => true,
            };
            if passed {
                if let (Some(entry), Some(_)) = (entry, filter) {
                    self.evidence.add(entry);
                }
                let value = self.eval(value)?;
                if !value.is_undefined() {
                    out.push(value);
                }
            }
            self.locals.truncate(outer);
        }
        Ok(Value::list(out))
    }

    fn sequence(&mut self, steps: &'a [Expr], within: Option<&'a Expr>) -> Eval<Value> {
        let within = match within {
            Some(within) => match self.eval(within)?.as_f64() {
                Some(within) => Some(within),
                None => return Ok(Value::Undefined),
            },
            None => None,
        };
        let mut moments = Vec::with_capacity(steps.len());
        for step in steps {
            let set = self.eval(step)?;
            let len = set.list_len().unwrap_or(0);
            self.spend(len)?;
            // An entry without a start time has no place in a sequence.
            let mut step: Vec<Moment> = (0..len)
                .filter_map(|at| set.list_item(at)?.as_entry())
                .filter_map(|entry| Some((self.scan.har.entries()[entry].started?, entry)))
                .collect();
            step.sort_unstable();
            moments.push(step);
        }
        let chain = first_chain(&moments, within);
        for &entry in chain.iter().flatten() {
            self.evidence.add(entry);
        }
        Ok(Value::Bool(chain.is_some()))
    }

    // Patterns.

    fn pattern(&self, pattern: PatternRef) -> usize {
        match pattern {
            PatternRef::Index(index) => index,
            PatternRef::Current => self.current_patterns.last().copied().unwrap_or(0),
        }
    }

    /// The matches in the pattern's own targets: in the current entry, or else in every
    /// entry that the rule can see. In the second case, the entries with a match count as
    /// evidence.
    fn own_hits(&mut self, pattern: usize) -> Eval<Rc<Vec<Hit>>> {
        if let Some(entry) = self.entry {
            return self.scan.own_hits(self.rule, pattern, entry);
        }
        let mut all = Vec::new();
        for entry in self.entries_in_scope() {
            let hits = self.scan.own_hits(self.rule, pattern, entry)?;
            self.spend(1 + hits.len())?;
            if !hits.is_empty() {
                self.evidence.add(entry);
            }
            all.extend(hits.iter().cloned());
        }
        Ok(Rc::new(all))
    }

    fn hits(&mut self, pattern: usize, place: Option<&'a Place>) -> Eval<Rc<Vec<Hit>>> {
        match place {
            None => self.own_hits(pattern),
            Some(Place::Target(entry, target)) => match self.eval(entry)?.as_entry() {
                Some(entry) => self.scan.target_hits(self.rule, pattern, *target, entry),
                None => Ok(Rc::default()),
            },
            Some(Place::Value(value, shape)) => {
                let value = self.eval(value)?;
                let path = Arc::from("");
                let limits = &self.scan.limits;
                let entries = self.scan.har.entries();
                let buffers = Buffers::of(entries, 0, &value, shape, &path, limits)?;
                let hits = find(&self.patterns[pattern], &buffers, limits)?;
                // Nothing remembers these, so a loop would search them again.
                for buffer in &buffers {
                    self.read(&buffer.bytes)?;
                }
                Ok(Rc::new(hits))
            }
        }
    }

    fn pattern_test(
        &mut self,
        pattern: PatternRef,
        place: Option<&'a Place>,
        at: Option<&'a (Expr, Option<Expr>)>,
    ) -> Eval<Value> {
        let pattern = self.pattern(pattern);
        let hits = self.hits(pattern, place)?;
        let Some((low, high)) = at else {
            return Ok(Value::Bool(!hits.is_empty()));
        };
        let low = self.eval(low)?;
        let high = match high {
            Some(high) => self.eval(high)?,
            None => low.clone(),
        };
        let (Some(low), Some(high)) = (low.as_f64(), high.as_f64()) else {
            return Ok(Value::Undefined);
        };
        let found = hits
            .iter()
            .any(|hit| (low..=high).contains(&(hit.start as f64)));
        Ok(Value::Bool(found))
    }

    /// A match by number, counting from 1.
    fn nth_hit(&mut self, pattern: PatternRef, index: Option<&'a Expr>) -> Eval<Option<Hit>> {
        let index = match index {
            Some(index) => self.eval(index)?.as_i64(),
            None => Some(1),
        };
        let pattern = self.pattern(pattern);
        let hits = self.hits(pattern, None)?;
        Ok(index
            .and_then(|index| usize::try_from(index).ok()?.checked_sub(1))
            .and_then(|at| hits.get(at).cloned()))
    }

    // Functions.

    fn call(&mut self, function: Function, args: &'a [Expr]) -> Eval<Value> {
        let values = self.eval_all(args)?;
        // The entries of a set passed to a function count as evidence.
        for (arg, value) in args.iter().zip(&values) {
            if let (Expr::Select(_), Value::List(set)) = (arg, value) {
                for entry in set.iter().filter_map(Value::as_entry) {
                    self.evidence.add(entry);
                }
            }
        }
        let first = values.first().unwrap_or(&Value::Undefined);
        let second = values.get(1).unwrap_or(&Value::Undefined);
        match function {
            Function::Count => return Ok(first.list_len().into()),
            Function::Abs => return Ok(measure::abs(first)),
            Function::Sum
            | Function::Min
            | Function::Max
            | Function::Mean
            | Function::StdDev
            | Function::Distinct
            | Function::Deltas => return self.list_function(function, first),
            _ => {}
        }
        let Some(text) = first.as_text() else {
            return Ok(Value::Undefined);
        };
        self.read(text)?;
        let deep = |_: JsonError| Limit::JsonNesting;
        Ok(match function {
            Function::Url => Value::Url(Arc::clone(text)),
            Function::Json => {
                let json = self.json(first)?;
                json.as_ref().map_or(Value::Undefined, Value::from_json)
            }
            Function::Jwt => convert::jwt(text, self.scan.limits.json_nesting).map_err(deep)?,
            Function::DateTime => Time::parse(text).map_or(Value::Undefined, Value::Time),
            Function::UrlDecode => {
                self.write(text.len())?;
                percent_decode(text).into()
            }
            Function::Base64Decode => {
                self.write(text.len())?;
                base64_decode(text).into()
            }
            Function::Lower => {
                self.write(text.len())?;
                text.to_ascii_lowercase().into()
            }
            Function::JsonPath => return self.json_path(first, second),
            Function::InDomain => {
                any_of(second, |domain| Some(test::in_domain(text, domain))).into()
            }
            Function::InCidr => any_of(second, |network| test::in_cidr(text, network)).into(),
            Function::Len => text.len().into(),
            Function::Entropy => measure::entropy(text).into(),
            Function::Md5 => hex(&Md5::digest(text)).into(),
            Function::Sha1 => hex(&Sha1::digest(text)).into(),
            Function::Sha256 => hex(&Sha256::digest(text)).into(),
            _ => Value::Undefined,
        })
    }

    fn list_function(&mut self, function: Function, list: &Value) -> Eval<Value> {
        let Some(items) = list.list_items() else {
            return Ok(Value::Undefined);
        };
        self.spend(items.len())?;
        Ok(match function {
            Function::Sum => measure::sum(&items),
            Function::Min => measure::extreme(&items, Ordering::Less),
            Function::Max => measure::extreme(&items, Ordering::Greater),
            Function::Mean => measure::mean(&items),
            Function::StdDev => measure::stddev(&items),
            Function::Distinct => measure::distinct(items),
            Function::Deltas => measure::deltas(&items),
            _ => Value::Undefined,
        })
    }

    fn json_path(&mut self, text: &Value, path: &Value) -> Eval<Value> {
        let path = path
            .as_text()
            .and_then(|path| std::str::from_utf8(path).ok());
        let Some(path) = path.and_then(JsonPath::parse) else {
            return Ok(Value::Undefined);
        };
        let Some(root) = self.json(text)? else {
            return Ok(Value::Undefined);
        };
        let found = path.query(&root, &mut self.steps);
        let found = found.map_err(|_exhausted| Limit::Steps)?;
        Ok(Value::list(found.iter().map(Value::from_json).collect()))
    }

    fn extract(&mut self, text: &'a Expr, regex: usize, group: &'a Expr) -> Eval<Value> {
        let text = self.eval(text)?;
        let group = self.eval(group)?.as_i64();
        let group = group.and_then(|group| usize::try_from(group).ok());
        let (Some(text), Some(group)) = (text.as_text(), group) else {
            return Ok(Value::Undefined);
        };
        self.read(text)?;
        Ok(extract::extract(
            text,
            &self.scan.program.regexes[regex],
            group,
        ))
    }
}

/// What a loop runs over.
enum Items {
    /// Every whole number from the first to the second.
    Range(i64, i64),

    /// A list, or a JSON object.
    Of(Value),
}

impl Items {
    fn len(&self) -> usize {
        match self {
            Self::Range(low, high) if low > high => 0,
            Self::Range(low, high) => {
                usize::try_from(high.abs_diff(*low)).map_or(usize::MAX, |len| len.saturating_add(1))
            }
            Self::Of(Value::Json(Json::Object(map))) => map.len(),
            Self::Of(list) => list.list_len().unwrap_or(0),
        }
    }

    /// An item and its key: a member's name, a named item's name, or a position.
    fn get(&self, at: usize, keyed: bool) -> (Value, Value) {
        match self {
            Self::Range(low, _) => {
                let offset = i64::try_from(at).unwrap_or(i64::MAX);
                (at.into(), Value::Int(low.saturating_add(offset)))
            }
            Self::Of(Value::Json(Json::Object(map))) => map
                .get_index(at)
                .map_or((Value::Undefined, Value::Undefined), |(key, value)| {
                    (Value::from(&**key), Value::from_json(value))
                }),
            Self::Of(Value::Named(_, items)) if keyed => {
                let part = |name| {
                    let part = items[at].as_object().and_then(|item| item.get(name));
                    stored_field(part, FieldType::String, 0)
                };
                (part("name"), part("value"))
            }
            Self::Of(list) => (at.into(), list.list_item(at).into()),
        }
    }
}

fn stored_field(json: Option<&Json>, ty: FieldType, owner: usize) -> Value {
    let Some(json) = json else {
        return Value::Undefined;
    };
    match (ty, json) {
        (FieldType::Bool, Json::Bool(_))
        | (FieldType::Number, Json::Int(_) | Json::Float(_))
        | (FieldType::String, Json::Str(_))
        | (FieldType::Dynamic, _) => Value::from_json(json),
        (FieldType::Url, Json::Str(text)) => Value::Url(Arc::clone(text)),
        (FieldType::Time, Json::Str(text)) => {
            Time::parse(text).map_or(Value::Undefined, Value::Time)
        }
        (FieldType::Named(kind), Json::Array(items)) => Value::Named(kind, Arc::clone(items)),
        (FieldType::Object(kind), Json::Object(map)) => Value::Object(Object {
            kind,
            owner,
            map: Arc::clone(map),
        }),
        _ => Value::Undefined,
    }
}

fn size_field(json: Option<&Json>) -> Value {
    match without_minus_one(json) {
        value @ (Value::Int(_) | Value::Float(_)) => value,
        _ => Value::Undefined,
    }
}

fn without_minus_one(json: Option<&Json>) -> Value {
    match json {
        Some(json) if json.as_f64() == Some(-1.0) => Value::Undefined,
        Some(json) => Value::from_json(json),
        None => Value::Undefined,
    }
}

/// The MIME type stored in a part of a request or response.
fn mime(object: &Object, part: &str) -> Value {
    let part = object.map.get(part).and_then(Json::as_object);
    let mime = part.and_then(|part| part.get("mimeType")?.as_str());
    mime.map(|mime| mime_essence(mime)).into()
}

fn item_value(item: &Json) -> Option<Value> {
    let value = item.as_object()?.get("value")?.as_str()?;
    Some(Value::String(Arc::clone(value)))
}

fn shifted(time: Time, ms: Option<f64>) -> Value {
    ms.and_then(|ms| time.plus_ms(ms))
        .map_or(Value::Undefined, Value::Time)
}

fn time_part(time: Time, part: TimePart) -> Value {
    match part {
        TimePart::Epoch => time.epoch_ms().into(),
        TimePart::Hour => time.hour().into(),
        TimePart::Weekday => time.weekday().into(),
        TimePart::Date => time.date().into(),
    }
}

fn url_part(raw: &[u8], part: UrlPart) -> Value {
    let url = Url::parse(raw);
    match part {
        UrlPart::Scheme => url.scheme().into(),
        UrlPart::Userinfo => url.userinfo().to_vec().into(),
        UrlPart::Host => url.host().into(),
        UrlPart::Site => url.site().into(),
        UrlPart::Port => url.port().map(i64::from).into(),
        UrlPart::Origin => url.origin().into(),
        UrlPart::Path => url.path().to_vec().into(),
        UrlPart::Segments => Value::list(url.segments().map(|s| s.to_vec().into()).collect()),
        UrlPart::Filename => url.filename().to_vec().into(),
        UrlPart::Ext => url.ext().into(),
        UrlPart::Query => url.query().to_vec().into(),
        UrlPart::Fragment => url.fragment().to_vec().into(),
        UrlPart::Decoded => url.decoded().into(),
    }
}

/// Arithmetic on numbers. Integers stay integers unless they overflow or are divided.
fn number_arith(op: ArithOp, left: &Value, right: &Value) -> Option<Value> {
    if let (Value::Int(a), Value::Int(b)) = (left, right) {
        let exact = match op {
            ArithOp::Add => a.checked_add(*b),
            ArithOp::Sub => a.checked_sub(*b),
            ArithOp::Mul => a.checked_mul(*b),
            ArithOp::Div => None,
        };
        if let Some(value) = exact {
            return Some(Value::Int(value));
        }
    }
    let (a, b) = (left.as_f64()?, right.as_f64()?);
    // Division by zero is not finite, and so is undefined.
    Some(Value::from(match op {
        ArithOp::Add => a + b,
        ArithOp::Sub => a - b,
        ArithOp::Mul => a * b,
        ArithOp::Div => a / b,
    }))
}

fn compare_text(op: CompareOp, left: &[u8], right: &[u8]) -> bool {
    let head = |len: usize| left.get(..len);
    let tail = |len: usize| left.len().checked_sub(len).map(|from| &left[from..]);
    let same = |part: Option<&[u8]>| part.is_some_and(|part| part.eq_ignore_ascii_case(right));
    match op {
        CompareOp::Contains => memmem::find(left, right).is_some(),
        CompareOp::IContains => {
            memmem::find(&left.to_ascii_lowercase(), &right.to_ascii_lowercase()).is_some()
        }
        CompareOp::StartsWith => left.starts_with(right),
        CompareOp::IStartsWith => same(head(right.len())),
        CompareOp::EndsWith => left.ends_with(right),
        CompareOp::IEndsWith => same(tail(right.len())),
        CompareOp::IEquals => left.eq_ignore_ascii_case(right),
        // The rest do not compare text byte by byte, and are handled by the caller.
        _ => false,
    }
}

/// Whether `test` is true for a string, or for any string in a list.
fn any_of(value: &Value, test: impl Fn(&[u8]) -> Option<bool>) -> Option<bool> {
    if let Some(text) = value.as_text() {
        return test(text);
    }
    let mut found = false;
    for item in value.list_items()? {
        found |= test(item.as_text()?)?;
    }
    Some(found)
}
