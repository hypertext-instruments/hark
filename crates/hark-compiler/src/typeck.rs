//! Checks one rule, and lowers it to the form the engine runs.

use std::collections::HashSet;

use hark_har::jsonpath::JsonPath;
use hark_har::schema::{
    self, BODY_PARTS, Field, FieldType, NamedKind, ObjectKind, TIME_PARTS, URL_PARTS,
};
use hark_har::time::Time;
use hark_har::url::parse_ip;
use hark_syntax::Diagnostic;
use hark_syntax::ast::{
    self, ArithOp, CompareOp, Expr as Ast, ExprKind, Name, Number, Path, PatternKind, PatternSet,
    Scope, Step,
};
use hark_syntax::span::Span;

use crate::builtins::{self, Function, Param, Signature};
use crate::cursor::{self, Item, ItemKind, Probe};
use crate::pattern::{self, compile_regex};
use crate::program::{Expr, MetaValue, Pattern, PatternRef, Place, Rule, Shape, Source, Target};
use crate::resolve::{State, Symbol};
use crate::suggest::closest;
use crate::types::{Extension, Type};

/// The longest chain of rules that refer to each other. It bounds how deeply the engine
/// recurses.
const MAX_REFERENCE_DEPTH: usize = 32;

/// What an expression can see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Context {
    /// Only constants.
    Constant,

    /// The current entry.
    Entry,

    /// The current page.
    Page,

    /// The log.
    Log,
}

/// `None` means that an error was reported, and that nothing more SHOULD be said about the
/// expression.
type Checked<T> = Option<T>;

/// An expression and its type.
type Typed = (Expr, Type);

pub(crate) struct Checker<'a> {
    state: &'a mut State,
    extensions: &'a [Extension],
    max_loop_nesting: usize,
    context: Context,
    locals: Vec<(String, Type)>,

    /// The sets, and where each is defined.
    selects: Vec<(String, Span)>,

    patterns: Vec<PatternInfo>,

    /// How many `for .. of` loops enclose the expression.
    pattern_loops: usize,

    loops: usize,
    deepest_loop: usize,
    reference_depth: usize,
}

struct PatternInfo {
    name: String,
    span: Span,
    used: bool,

    /// All of the definition.
    definition: Span,
}

impl<'a> Checker<'a> {
    pub(crate) const fn new(
        state: &'a mut State,
        extensions: &'a [Extension],
        max_loop_nesting: usize,
    ) -> Self {
        Self {
            state,
            extensions,
            max_loop_nesting,
            context: Context::Constant,
            locals: Vec::new(),
            selects: Vec::new(),
            patterns: Vec::new(),
            pattern_loops: 0,
            loops: 0,
            deepest_loop: 0,
            reference_depth: 0,
        }
    }

    // Messages.

    fn report(&mut self, diagnostic: Diagnostic) {
        self.state.diagnostics.push(diagnostic);
    }

    fn error<T>(&mut self, span: Span, message: impl Into<String>) -> Checked<T> {
        self.report(Diagnostic::error(span, message));
        None
    }

    fn error_with_help<T>(
        &mut self,
        span: Span,
        message: impl Into<String>,
        help: impl Into<String>,
    ) -> Checked<T> {
        self.report(Diagnostic::error(span, message).with_help(help));
        None
    }

    fn unknown<T>(&mut self, what: &str, name: &Name, candidates: Vec<&str>) -> Checked<T> {
        let error = Diagnostic::error(name.span, format!("unknown {what} `{}`", name.text));
        self.report(match closest(&name.text, candidates) {
            Some(candidate) => error.with_help(format!("did you mean `{candidate}`?")),
            None => error,
        });
        None
    }

    fn accept<T>(&mut self, result: Result<T, Diagnostic>) -> Checked<T> {
        result.map_err(|error| self.report(error)).ok()
    }

    // Questions of an editor.

    /// Answers if the question is about the name at `span`.
    fn answer(&mut self, span: Span, items: impl FnOnce(&Self, &Probe) -> Vec<Item>) {
        let Some(probe) = self.state.probe.take() else {
            return;
        };
        let answer = probe.is_about(span).then(|| items(self, &probe));
        let probe = self.state.probe.insert(probe);
        if let Some(answer) = answer {
            probe.answer(answer);
        }
    }

    /// Checks arguments that an error keeps from being checked, in case the cursor is there.
    fn look_into(&mut self, args: &[Ast]) {
        if self.state.probe.is_some() {
            for arg in args {
                self.expr(arg);
            }
        }
    }

    /// Every name that an expression can start with, in the order in which they hide each
    /// other.
    fn visible(&self, probe: &Probe) -> Vec<Item> {
        let mut items = self.visible_variables();
        items.extend(self.selects.iter().map(|(name, definition)| {
            let definition = probe.definition(*definition);
            Item::new(name, ItemKind::Set, definition, "")
        }));
        let mut symbols: Vec<_> = self.state.symbols.iter().collect();
        symbols.sort_by_key(|(name, _)| *name);
        for (name, symbol) in symbols {
            let is_usable = match symbol {
                Symbol::Constant(..) | Symbol::Regex(_) => true,
                Symbol::External(..) | Symbol::Extension(_) => self.context != Context::Constant,
                Symbol::Rule(_, scope) => match self.context {
                    Context::Constant => false,
                    Context::Entry => *scope == Scope::Entry,
                    Context::Page | Context::Log => true,
                },
            };
            if is_usable {
                let extension =
                    || Item::new(name, ItemKind::Extension, format!("import {name:?}"), "");
                let known = probe.definitions.get(name).cloned();
                items.push(known.unwrap_or_else(extension));
            }
        }
        items.extend(self.visible_builtins());
        let mut seen = HashSet::new();
        items.retain(|item| seen.insert(item.name.clone()));
        // A function is called, so nothing but a rule hides it.
        let is_rule = |name: &str| matches!(self.state.symbols.get(name), Some(Symbol::Rule(..)));
        let functions = builtins::FUNCTIONS.iter();
        items.extend(
            functions
                .filter(|function| !is_rule(function.name))
                .map(Item::function),
        );
        items
    }

    fn visible_variables(&self) -> Vec<Item> {
        let mut seen = HashSet::new();
        self.locals
            .iter()
            .rev()
            .filter(|(name, _)| seen.insert(name))
            .map(|(name, ty)| Item::value(name, ItemKind::Variable, ty, ""))
            .collect()
    }

    /// The names of values that HARK defines.
    fn visible_builtins(&self) -> Vec<Item> {
        let object = |name, kind, doc| Item::value(name, ItemKind::Field, &Type::Object(kind), doc);
        let entries = |doc| Item::value("entries", ItemKind::Field, &Type::entries(), doc);
        let mut items = match self.context {
            Context::Constant => return Vec::new(),
            Context::Entry => {
                let mut items = cursor::fields(ObjectKind::Entry);
                items.push(object("entry", ObjectKind::Entry, "The current entry."));
                items.push(entries("Every entry of the file."));
                items
            }
            Context::Page => vec![
                object("page", ObjectKind::Page, "The current page."),
                entries("The entries of the current page."),
            ],
            Context::Log => vec![entries("Every entry of the file.")],
        };
        let pages = Type::list(Type::Object(ObjectKind::Page));
        items.push(Item::value(
            "pages",
            ItemKind::Field,
            &pages,
            "Every page of the file.",
        ));
        items.push(object("log", ObjectKind::Log, "The whole file."));
        items
    }

    /// The places that a pattern can search.
    fn visible_places(&self) -> Vec<Item> {
        let mut items = self.visible_variables();
        if self.context == Context::Entry {
            let fields = self.visible_builtins();
            let is_place = |item: &Item| !matches!(item.name.as_str(), "entries" | "pages" | "log");
            items.extend(fields.into_iter().filter(is_place));
        }
        items
    }

    fn visible_patterns(&self, probe: &Probe, sigil: char) -> Vec<Item> {
        let named = self.patterns.iter().filter(|pattern| pattern.name != "$");
        named
            .map(|pattern| {
                let name = format!("{sigil}{}", &pattern.name[1..]);
                let definition = probe.definition(pattern.definition);
                Item::new(name, ItemKind::Pattern, definition, "")
            })
            .collect()
    }

    // Rules.

    pub(crate) fn rule(&mut self, rule: &ast::Rule) {
        self.context = match rule.scope {
            Scope::Entry => Context::Entry,
            Scope::Page => Context::Page,
            Scope::Log => Context::Log,
        };
        let meta = self.meta(rule);
        let patterns = self.pattern_definitions(rule);
        let selects = self.select_definitions(rule);
        let condition = self
            .condition(&rule.condition, "the condition")
            .unwrap_or(Expr::Bool(false));

        let unused = self.patterns.iter().filter(|pattern| !pattern.used);
        let warnings: Vec<_> = unused
            .map(|pattern| {
                let message = format!("pattern `{}` is not used", pattern.name);
                Diagnostic::warning(pattern.span, message)
            })
            .collect();
        self.state.diagnostics.extend(warnings);
        if self.deepest_loop > self.max_loop_nesting {
            let message = format!(
                "loops nest {} deep, over the limit of {}, so this rule will report an error",
                self.deepest_loop, self.max_loop_nesting
            );
            self.report(Diagnostic::warning(rule.name.span, message));
        }
        if self.reference_depth > MAX_REFERENCE_DEPTH {
            let message = format!("rules refer to each other more than {MAX_REFERENCE_DEPTH} deep");
            self.report(Diagnostic::error(rule.name.span, message));
        }
        self.state.reference_depths.push(self.reference_depth);
        self.state.program.rules.push(Rule {
            name: rule.name.text.clone(),
            private: rule.private,
            global: rule.global,
            tags: rule.tags.iter().map(|tag| tag.text.clone()).collect(),
            meta,
            scope: rule.scope,
            patterns,
            selects,
            condition,
            loop_nesting: self.deepest_loop,
        });
    }

    fn meta(&mut self, rule: &ast::Rule) -> Vec<(String, MetaValue)> {
        let mut meta: Vec<(String, MetaValue)> = Vec::with_capacity(rule.meta.len());
        for (name, value) in &rule.meta {
            if meta.iter().any(|(earlier, _)| *earlier == name.text) {
                self.report(Diagnostic::error(
                    name.span,
                    format!("`{}` is already defined in this rule", name.text),
                ));
            }
            let value = match value {
                ast::MetaValue::String(text) => {
                    MetaValue::String(String::from_utf8_lossy(&text.value).into_owned())
                }
                ast::MetaValue::Number(Number::Int(value)) => MetaValue::Int(*value),
                ast::MetaValue::Number(Number::Float(value)) => MetaValue::Float(*value),
                ast::MetaValue::Bool(value) => MetaValue::Bool(*value),
            };
            meta.push((name.text.clone(), value));
        }
        meta
    }

    fn pattern_definitions(&mut self, rule: &ast::Rule) -> Vec<Pattern> {
        let mut patterns = Vec::with_capacity(rule.patterns.len());
        for definition in &rule.patterns {
            let name = format!("${}", definition.name.text);
            let anonymous = definition.name.text.is_empty();
            if !anonymous && self.patterns.iter().any(|earlier| earlier.name == name) {
                self.report(Diagnostic::error(
                    definition.name.span,
                    format!("pattern `{name}` is already defined in this rule"),
                ));
            }
            // Registered even if it turns out to be wrong, so that uses are not errors too.
            self.patterns.push(PatternInfo {
                name: name.clone(),
                span: definition.name.span,
                used: false,
                definition: pattern_span(definition),
            });
            let targets = self.own_targets(definition);
            let Some(compiled) = self.accept(pattern::compile(definition)) else {
                continue;
            };
            if !compiled.has_fixed_bytes {
                self.report(
                    Diagnostic::warning(
                        definition.name.span,
                        format!("pattern `{name}` has no fixed bytes to search for"),
                    )
                    .with_help("it is tried at every position, and may match a great deal"),
                );
            }
            let has = |wanted| {
                definition
                    .modifiers
                    .iter()
                    .any(|(found, _)| *found == wanted)
            };
            patterns.push(Pattern {
                name,
                matcher: compiled.matcher,
                private: has(ast::Modifier::Private),
                redact: has(ast::Modifier::Redact),
                targets,
            });
        }
        patterns
    }

    /// The places a pattern searches unless a condition says otherwise.
    fn own_targets(&mut self, definition: &ast::Pattern) -> Vec<usize> {
        // These name parts of an entry in every scope.
        let outer = std::mem::replace(&mut self.context, Context::Entry);
        let mut targets = Vec::new();
        for path in &definition.targets {
            match self.place(path) {
                Some(Place::Target(_, target)) => targets.push(target),
                Some(Place::Value(..)) => {
                    self.error::<()>(path.span, "a pattern can only search a part of an entry");
                }
                None => {}
            }
        }
        self.context = outer;
        if definition.targets.is_empty() {
            let bodies = |name| {
                let object = schema::field(ObjectKind::Entry, name)?;
                let FieldType::Object(kind) = object.ty else {
                    return None;
                };
                let object = Expr::Field(Box::new(Expr::CurrentEntry), object);
                let body = Expr::Field(Box::new(object), schema::field(kind, "body")?);
                Some((body, Shape::String, format!("{name}.body")))
            };
            let defaults = if matches!(definition.kind, PatternKind::Hex(..)) {
                vec![bodies("request"), bodies("response")]
            } else {
                vec![Some((Expr::CurrentEntry, Shape::Entry, "entry".to_owned()))]
            };
            for (value, shape, path) in defaults.into_iter().flatten() {
                targets.push(self.intern(value, shape, path));
            }
        }
        targets
    }

    fn select_definitions(&mut self, rule: &ast::Rule) -> Vec<Expr> {
        if let (Scope::Entry, Some(select)) = (rule.scope, rule.selects.first()) {
            self.report(
                Diagnostic::error(
                    select.name.span,
                    "`select` needs `scope: page` or `scope: log`",
                )
                .with_help("an entry rule sees one entry at a time, so it has no sets"),
            );
        }
        let outer = std::mem::replace(&mut self.context, Context::Entry);
        let mut predicates = Vec::with_capacity(rule.selects.len());
        let mut names: Vec<(String, Span)> = Vec::with_capacity(rule.selects.len());
        for select in &rule.selects {
            if names.iter().any(|(name, _)| *name == select.name.text) {
                self.report(Diagnostic::error(
                    select.name.span,
                    format!("set `{}` is already defined in this rule", select.name.text),
                ));
            }
            let predicate = self.condition(&select.predicate, "a set's predicate");
            predicates.push(predicate.unwrap_or(Expr::Bool(false)));
            let definition = select.name.span.to(select.predicate.span);
            names.push((select.name.text.clone(), definition));
        }
        // Visible only now: a predicate tests one entry, and cannot refer to a set.
        self.selects = names;
        self.context = outer;
        predicates
    }

    /// Checks an expression that decides something.
    fn condition(&mut self, ast: &Ast, what: &str) -> Checked<Expr> {
        let (expr, ty) = self.expr(ast)?;
        match ty {
            Type::Bool | Type::Dynamic => Some(expr),
            Type::List(_) => self.error_with_help(
                ast.span,
                format!("{what} must be a boolean, but this is {ty}"),
                "test whether a list has items with `count(...) > 0`",
            ),
            _ => self.error(
                ast.span,
                format!("{what} must be a boolean, but this is {ty}"),
            ),
        }
    }

    fn operand(&mut self, ast: &Ast, operator: &str) -> Checked<Expr> {
        self.condition(ast, &format!("an operand of `{operator}`"))
    }

    /// Checks an expression outside any rule.
    pub(crate) fn value(&mut self, ast: &Ast, context: Context) -> Checked<Typed> {
        self.context = context;
        self.expr(ast)
    }

    // Expressions. Each kind has its own function, because `expr` is on the stack once per
    // level of nesting.

    fn expr(&mut self, ast: &Ast) -> Checked<Typed> {
        let checked = self.checked_expr(ast);
        if checked.is_none() && self.state.probe.is_some() {
            return Some((Expr::Bool(false), Type::Dynamic));
        }
        checked
    }

    fn checked_expr(&mut self, ast: &Ast) -> Checked<Typed> {
        let boolean = |expr| Some((expr, Type::Bool));
        match &ast.kind {
            ExprKind::Str(value) => Some((Expr::String(value.as_slice().into()), Type::String)),
            ExprKind::Number(value) => Some((number(*value), Type::Number)),
            ExprKind::Bool(value) => boolean(Expr::Bool(*value)),
            ExprKind::Regex(_) => self.error(
                ast.span,
                "a regular expression can only follow `matches`, or be passed to `extract()`",
            ),
            ExprKind::Path(path) => self.path(path),
            ExprKind::Pattern { name, target, at } => {
                self.pattern_test(name, target.as_deref(), at.as_deref())
            }
            ExprKind::Count { name, target } => {
                let pattern = self.pattern_ref(name, '#');
                let place = self.optional_place(target.as_deref())?;
                let count = Expr::Count {
                    pattern: pattern?,
                    place,
                };
                Some((count, Type::Number))
            }
            ExprKind::Offset { name, index } => {
                let pattern = self.pattern_ref(name, '@');
                let index = self.optional_number(index.as_deref())?;
                Some((Expr::Offset(pattern?, index), Type::Number))
            }
            ExprKind::Length { name, index } => {
                let pattern = self.pattern_ref(name, '!');
                let index = self.optional_number(index.as_deref())?;
                Some((Expr::Length(pattern?, index), Type::Number))
            }
            ExprKind::Of {
                quantifier,
                set,
                target,
            } => {
                let patterns = self.pattern_set(set);
                let place = self.optional_place(target.as_deref())?;
                boolean(Expr::Of {
                    quantifier: *quantifier,
                    patterns: patterns?,
                    place,
                })
            }
            ExprKind::ForPatterns {
                quantifier,
                set,
                body,
            } => {
                let patterns = self.pattern_set(set);
                self.pattern_loops += 1;
                let body = self.in_loop(|checker| checker.condition(body, "a loop's test"));
                self.pattern_loops -= 1;
                boolean(Expr::ForPatterns {
                    quantifier: *quantifier,
                    patterns: patterns?,
                    body: Box::new(body?),
                })
            }
            ExprKind::For {
                quantifier,
                vars,
                source,
                body,
            } => self.for_loop(*quantifier, vars, source, body),
            ExprKind::Sequence { steps, within } => self.sequence(steps, within.as_deref()),
            ExprKind::With { bindings, body } => self.with(bindings, body),
            ExprKind::List(items) => self.list(items),
            ExprKind::Comprehension {
                value,
                var,
                source,
                filter,
            } => self.comprehension(value, var, source, filter.as_deref()),
            ExprKind::Not(inner) => boolean(Expr::Not(Box::new(self.operand(inner, "not")?))),
            ExprKind::Defined(inner) => {
                let (inner, _) = self.expr(inner)?;
                boolean(Expr::Defined(Box::new(inner)))
            }
            ExprKind::Neg(inner) => Some((Expr::Neg(Box::new(self.number(inner)?)), Type::Number)),
            ExprKind::And(operands) => boolean(Expr::And(self.operands(operands, "and")?)),
            ExprKind::Or(operands) => boolean(Expr::Or(self.operands(operands, "or")?)),
            ExprKind::Coalesce(left, right) => {
                let left = self.expr(left);
                let (right, right_ty) = self.expr(right)?;
                let (left, left_ty) = left?;
                let expr = Expr::Coalesce(Box::new(left), Box::new(right));
                Some((expr, left_ty.union(&right_ty)))
            }
            ExprKind::Arith(first, rest) => self.arith(first, rest),
            ExprKind::Compare(op, left, right) => self.compare(ast.span, *op, left, right),
            ExprKind::In(item, source) => self.membership(ast.span, item, source),
        }
    }

    fn operands(&mut self, operands: &[Ast], operator: &str) -> Checked<Vec<Expr>> {
        // Collected first, so that errors in every operand are reported.
        let checked: Vec<_> = operands
            .iter()
            .map(|operand| self.operand(operand, operator))
            .collect();
        checked.into_iter().collect()
    }

    fn number(&mut self, ast: &Ast) -> Checked<Expr> {
        let (expr, ty) = self.expr(ast)?;
        if ty.can_be(&Type::Number) {
            Some(expr)
        } else {
            self.error(ast.span, format!("expected a number, found {ty}"))
        }
    }

    fn optional_number(&mut self, ast: Option<&Ast>) -> Checked<Option<Box<Expr>>> {
        ast.map_or(Some(None), |ast| {
            self.number(ast).map(|expr| Some(Box::new(expr)))
        })
    }

    fn list(&mut self, items: &[Ast]) -> Checked<Typed> {
        let checked: Vec<_> = items.iter().map(|item| self.expr(item)).collect();
        let checked = checked.into_iter().collect::<Option<Vec<_>>>()?;
        let mut item_ty = None;
        let mut exprs = Vec::with_capacity(checked.len());
        for (expr, ty) in checked {
            exprs.push(expr);
            item_ty = Some(match item_ty {
                None => ty,
                Some(earlier) => ty.union(&earlier),
            });
        }
        let ty = Type::list(item_ty.unwrap_or(Type::Dynamic));
        Some((Expr::List(exprs), ty))
    }

    fn arith(&mut self, first: &Ast, rest: &[(ArithOp, Ast)]) -> Checked<Typed> {
        let (first_expr, mut ty) = self.expr(first)?;
        let mut span = first.span;
        let mut operands = Vec::with_capacity(rest.len());
        for (op, right) in rest {
            let (expr, right_ty) = self.expr(right)?;
            span = span.to(right.span);
            let Some(result) = arith_type(*op, &ty, &right_ty) else {
                let (verb, preposition) = match op {
                    ArithOp::Add => ("add", "to"),
                    ArithOp::Sub => ("subtract", "from"),
                    ArithOp::Mul => ("multiply", "with"),
                    ArithOp::Div => ("divide by", "in"),
                };
                return self.error(span, format!("cannot {verb} {right_ty} {preposition} {ty}"));
            };
            ty = result;
            operands.push((*op, expr));
        }
        Some((Expr::Arith(Box::new(first_expr), operands), ty))
    }

    fn compare(&mut self, span: Span, op: CompareOp, left: &Ast, right: &Ast) -> Checked<Typed> {
        if op == CompareOp::Matches {
            return self.matches(left, right);
        }
        let left_typed = self.expr(left);
        let (right_expr, right_ty) = self.expr(right)?;
        let (left_expr, left_ty) = left_typed?;
        let supported = match op {
            CompareOp::Eq | CompareOp::Ne => true,
            CompareOp::Lt | CompareOp::Le | CompareOp::Gt | CompareOp::Ge => {
                let ordered = |ty: &Type| {
                    ty.can_be_string() || matches!(ty, Type::Number | Type::Time | Type::Dynamic)
                };
                ordered(&left_ty) && ordered(&right_ty)
            }
            _ => {
                for (ast, ty) in [(left, &left_ty), (right, &right_ty)] {
                    if !ty.can_be_string() {
                        return self.error(
                            ast.span,
                            format!("`{op}` compares strings, but this is {ty}"),
                        );
                    }
                }
                true
            }
        };
        if !supported || !left_ty.can_be(&right_ty) {
            let message = format!("`{op}` cannot compare {left_ty} with {right_ty}");
            let error = Diagnostic::error(span, message);
            let is_time = |ty: &Type| *ty == Type::Time;
            self.report(
                if (is_time(&left_ty) && right_ty.is_string())
                    || (is_time(&right_ty) && left_ty.is_string())
                {
                    error.with_help("turn the string into a time with `datetime(...)`")
                } else {
                    error
                },
            );
            return None;
        }
        let expr = Expr::Compare(op, Box::new(left_expr), Box::new(right_expr));
        Some((expr, Type::Bool))
    }

    fn matches(&mut self, left: &Ast, right: &Ast) -> Checked<Typed> {
        let (expr, ty) = self.expr(left)?;
        if !ty.can_be_string() {
            return self.error(
                left.span,
                format!("`matches` tests a string, but this is {ty}"),
            );
        }
        let regex = self.regex(
            right,
            "`matches` needs a regular expression, such as `/^a/`",
        )?;
        Some((Expr::Matches(Box::new(expr), regex), Type::Bool))
    }

    /// A regular expression, or a constant that is one.
    fn regex(&mut self, ast: &Ast, message: &str) -> Checked<usize> {
        match &ast.kind {
            ExprKind::Regex(literal) => {
                let regex = self.accept(compile_regex(literal))?;
                self.state.program.regexes.push(regex);
                return Some(self.state.program.regexes.len() - 1);
            }
            ExprKind::Path(path) if path.args.is_none() && path.steps.is_empty() => {
                self.answer(path.head.span, |checker, probe| {
                    let is_regex = |item: &Item| {
                        let symbol = checker.state.symbols.get(&item.name);
                        matches!(symbol, Some(Symbol::Regex(_)))
                    };
                    let mut items = checker.visible(probe);
                    items.retain(is_regex);
                    items
                });
                if let Some(Symbol::Regex(index)) = self.symbol(&path.head.text) {
                    return Some(index);
                }
            }
            _ => {}
        }
        self.error(ast.span, message)
    }

    fn membership(&mut self, span: Span, item: &Ast, source: &ast::Source) -> Checked<Typed> {
        let item_typed = self.expr(item);
        let (source, item_ty) = match source {
            ast::Source::Range(low, high) => self.range(low, high)?,
            ast::Source::Expr(list) => {
                let (expr, ty) = self.expr(list)?;
                let item_ty = match ty {
                    Type::List(item) => *item,
                    Type::Dynamic => Type::Dynamic,
                    Type::Named(_) => {
                        return self.error_with_help(
                            list.span,
                            format!("`in` needs a list of values, but this is {ty}"),
                            "test for a name with `.has(...)`",
                        );
                    }
                    ty if ty.is_string() => {
                        return self.error_with_help(
                            list.span,
                            format!("`in` needs a list or a range, but this is {ty}"),
                            "look for text inside a string with `contains`",
                        );
                    }
                    ty => {
                        return self.error(
                            list.span,
                            format!("`in` needs a list or a range, but this is {ty}"),
                        );
                    }
                };
                (Source::List(Box::new(expr)), item_ty)
            }
        };
        let (expr, ty) = item_typed?;
        if !ty.can_be(&item_ty) {
            return self.error(
                span,
                format!("{ty} cannot be in a list or range of {item_ty}"),
            );
        }
        Some((Expr::In(Box::new(expr), source), Type::Bool))
    }

    /// A range and the type of its limits.
    fn range(&mut self, low: &Ast, high: &Ast) -> Checked<(Source, Type)> {
        let low_typed = self.expr(low);
        let (high_expr, high_ty) = self.expr(high)?;
        let (low_expr, low_ty) = low_typed?;
        for (ast, ty) in [(low, &low_ty), (high, &high_ty)] {
            if !matches!(ty, Type::Number | Type::Time | Type::Dynamic) {
                return self.error(
                    ast.span,
                    format!("a range goes between numbers or times, but this is {ty}"),
                );
            }
        }
        if !low_ty.can_be(&high_ty) {
            return self.error(
                low.span.to(high.span),
                format!("a range cannot go from {low_ty} to {high_ty}"),
            );
        }
        let source = Source::Range(Box::new(low_expr), Box::new(high_expr));
        Some((source, low_ty.union(&high_ty)))
    }

    // Loops and names.

    fn in_loop<T>(&mut self, check: impl FnOnce(&mut Self) -> T) -> T {
        self.loops += 1;
        self.deepest_loop = self.deepest_loop.max(self.loops);
        let result = check(self);
        self.loops -= 1;
        result
    }

    fn with_locals<T>(
        &mut self,
        locals: impl IntoIterator<Item = (String, Type)>,
        check: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let outer = self.locals.len();
        self.locals.extend(locals);
        let result = check(self);
        self.locals.truncate(outer);
        result
    }

    fn for_loop(
        &mut self,
        quantifier: ast::Quantifier,
        vars: &[Name],
        source: &ast::Source,
        body: &Ast,
    ) -> Checked<Typed> {
        let keyed = vars.len() == 2;
        let (source, key_ty, item_ty) = match source {
            ast::Source::Range(low, high) => {
                let (source, _) = self.range(low, high)?;
                if keyed {
                    return self.error(vars[1].span, "a range has no keys");
                }
                (source, Type::Number, Type::Number)
            }
            ast::Source::Expr(list) => {
                let (expr, ty) = self.expr(list)?;
                let (key_ty, item_ty) = match ty {
                    Type::List(item) => (Type::Number, *item),
                    Type::Named(_) if keyed => (Type::String, Type::String),
                    Type::Named(kind) => (Type::Number, Type::Object(kind.item())),
                    Type::Dynamic => (Type::Dynamic, Type::Dynamic),
                    ty => {
                        return self.error(
                            list.span,
                            format!("a loop needs a list or a range, but this is {ty}"),
                        );
                    }
                };
                (Source::List(Box::new(expr)), key_ty, item_ty)
            }
        };
        let types = if keyed {
            vec![key_ty, item_ty]
        } else {
            vec![item_ty]
        };
        let locals = vars.iter().map(|name| name.text.clone()).zip(types);
        let body = self.with_locals(locals, |checker| {
            checker.in_loop(|checker| checker.condition(body, "a loop's test"))
        })?;
        let expr = Expr::For {
            quantifier,
            keyed,
            source,
            body: Box::new(body),
        };
        Some((expr, Type::Bool))
    }

    fn comprehension(
        &mut self,
        value: &Ast,
        var: &Name,
        source: &Ast,
        filter: Option<&Ast>,
    ) -> Checked<Typed> {
        let (source_expr, ty) = self.expr(source)?;
        let item_ty = match ty {
            Type::List(item) => *item,
            Type::Named(kind) => Type::Object(kind.item()),
            Type::Dynamic => Type::Dynamic,
            ty => {
                return self.error(source.span, format!("expected a list, but this is {ty}"));
            }
        };
        let locals = [(var.text.clone(), item_ty)];
        let (value, filter) = self.with_locals(locals, |checker| {
            checker.in_loop(|checker| {
                let value = checker.expr(value);
                let filter = filter.map(|filter| checker.condition(filter, "`where`"));
                (value, filter)
            })
        });
        let (value, value_ty) = value?;
        let filter = match filter {
            Some(filter) => Some(Box::new(filter?)),
            None => None,
        };
        let expr = Expr::Comprehension {
            value: Box::new(value),
            source: Box::new(source_expr),
            filter,
        };
        Some((expr, Type::list(value_ty)))
    }

    fn with(&mut self, bindings: &[(Name, Ast)], body: &Ast) -> Checked<Typed> {
        let outer = self.locals.len();
        let mut values = Vec::with_capacity(bindings.len());
        let mut failed = false;
        for (name, value) in bindings {
            // Each value can use the names before it.
            let (expr, ty) = self.expr(value).unwrap_or_else(|| {
                failed = true;
                (Expr::Bool(false), Type::Dynamic)
            });
            values.push(expr);
            self.locals.push((name.text.clone(), ty));
        }
        let body = self.expr(body);
        self.locals.truncate(outer);
        let (body, ty) = body?;
        (!failed).then(|| (Expr::With(values, Box::new(body)), ty))
    }

    fn sequence(&mut self, steps: &[Name], within: Option<&Ast>) -> Checked<Typed> {
        let mut exprs = Vec::with_capacity(steps.len());
        for step in steps {
            self.answer(step.span, |checker, probe| {
                let mut items = checker.visible(probe);
                items.retain(|item| matches!(item.kind, ItemKind::Set | ItemKind::Variable));
                items
            });
            let (expr, ty) = self.name(step)?;
            if ty != Type::entries() {
                return self.error(
                    step.span,
                    format!("`->` joins sets of entries, but `{}` is {ty}", step.text),
                );
            }
            exprs.push(expr);
        }
        let within = self.optional_number(within)?;
        let expr = Expr::Sequence {
            steps: exprs,
            within,
        };
        Some((expr, Type::Bool))
    }

    // Patterns.

    fn pattern_ref(&mut self, name: &Name, sigil: char) -> Checked<PatternRef> {
        self.answer(name.span, |checker, probe| {
            checker.visible_patterns(probe, sigil)
        });
        if name.text.is_empty() {
            if self.pattern_loops > 0 {
                return Some(PatternRef::Current);
            }
            return self.error_with_help(
                name.span,
                format!("`{sigil}` alone needs an enclosing `for ... of` loop"),
                "an anonymous pattern can only be reached through `them` or `$*`",
            );
        }
        let wanted = format!("${}", name.text);
        if let Some(index) = self.patterns.iter().position(|p| p.name == wanted) {
            self.patterns[index].used = true;
            return Some(PatternRef::Index(index));
        }
        let names: Vec<String> = self.patterns.iter().map(|p| p.name.clone()).collect();
        let name = Name {
            text: wanted,
            span: name.span,
        };
        self.unknown("pattern", &name, names.iter().map(String::as_str).collect())
    }

    fn pattern_set(&mut self, set: &PatternSet) -> Checked<Vec<usize>> {
        let mut out = Vec::new();
        match set {
            PatternSet::Them(span) => {
                if self.patterns.is_empty() {
                    return self.error(*span, "this rule has no patterns");
                }
                out.extend(0..self.patterns.len());
            }
            PatternSet::List(items) => {
                for item in items {
                    if !item.wildcard {
                        if let PatternRef::Index(index) = self.pattern_ref(&item.name, '$')? {
                            out.push(index);
                        } else {
                            return self.error(item.name.span, "a set names patterns");
                        }
                        continue;
                    }
                    let prefix = format!("${}", item.name.text);
                    let before = out.len();
                    out.extend(
                        (0..self.patterns.len())
                            .filter(|&index| self.patterns[index].name.starts_with(&prefix)),
                    );
                    if out.len() == before {
                        return self.error(
                            item.name.span,
                            format!("no pattern of this rule starts with `{prefix}`"),
                        );
                    }
                }
            }
        }
        // `($a, $a*)` names `$a` once.
        let mut seen = vec![false; self.patterns.len()];
        out.retain(|&index| !std::mem::replace(&mut seen[index], true));
        for &index in &out {
            self.patterns[index].used = true;
        }
        Some(out)
    }

    fn pattern_test(
        &mut self,
        name: &Name,
        target: Option<&Path>,
        at: Option<&ast::Source>,
    ) -> Checked<Typed> {
        let pattern = self.pattern_ref(name, '$');
        let place = self.optional_place(target);
        let at = match at {
            None => None,
            Some(ast::Source::Expr(offset)) => Some(Box::new((self.number(offset)?, None))),
            Some(ast::Source::Range(low, high)) => {
                let low = self.number(low);
                let high = self.number(high)?;
                Some(Box::new((low?, Some(high))))
            }
        };
        let expr = Expr::Pattern {
            pattern: pattern?,
            place: place?,
            at,
        };
        Some((expr, Type::Bool))
    }

    fn optional_place(&mut self, target: Option<&Path>) -> Checked<Option<Place>> {
        target.map_or(Some(None), |path| self.place(path).map(Some))
    }

    /// Checks a path that names somewhere to search.
    fn place(&mut self, path: &Path) -> Checked<Place> {
        self.answer(path.head.span, |checker, _| checker.visible_places());
        // A part of an entry that does not depend on any variable gets a number, so that
        // the engine can remember what it found there.
        if let Some((entry, prefix)) = self.entry_root(path) {
            if path.steps.iter().all(is_fixed_step) {
                let (value, shape) = if prefix {
                    self.searchable(Expr::CurrentEntry, entry_type(), &path.steps, path.span)?
                } else {
                    let (value, ty) = self.entry_field(&path.head)?;
                    let messages = path.head.text == "_webSocketMessages";
                    if messages && path.steps.is_empty() {
                        (value, Shape::Messages)
                    } else {
                        self.searchable(value, ty, &path.steps, path.span)?
                    }
                };
                let text = target_path(path, prefix);
                let target = self.intern(value, shape, text);
                return Some(Place::Target(Box::new(entry), target));
            }
        }
        let (value, ty) = self.head(path)?;
        let steps = &path.steps[self.consumed_steps(path)..];
        let (value, shape) = self.searchable(value, ty, steps, path.span)?;
        Some(Place::Value(Box::new(value), shape))
    }

    /// If a path starts at an entry, that entry, and whether the path's first name is the
    /// entry itself rather than one of its fields.
    fn entry_root(&self, path: &Path) -> Option<(Expr, bool)> {
        let name = path.head.text.as_str();
        if path.args.is_some() {
            return None;
        }
        if let Some(index) = self.local(name) {
            let is_entry = self.locals[index].1 == entry_type();
            return is_entry.then_some((Expr::Local(index), true));
        }
        if self.context != Context::Entry || self.symbol(name).is_some() {
            return None;
        }
        if name == "entry" {
            return Some((Expr::CurrentEntry, true));
        }
        let is_field = name.starts_with('_') || schema::field(ObjectKind::Entry, name).is_some();
        is_field.then_some((Expr::CurrentEntry, false))
    }

    /// Follows `steps` from a value, and works out how to search what they lead to.
    fn searchable(
        &mut self,
        value: Expr,
        ty: Type,
        steps: &[Step],
        span: Span,
    ) -> Checked<(Expr, Shape)> {
        // `headers["name"]` is one value in an expression, but every such value here.
        if let Some((Step::Index(index), before)) = steps.split_last() {
            if let ExprKind::Str(name) = &index.kind {
                let (list, list_ty) = self.steps(value.clone(), ty.clone(), before)?;
                if let Type::Named(kind) = list_ty {
                    return Some((list, Shape::Values(kind, name.as_slice().into())));
                }
            }
        }
        let is_entry = ty == entry_type();
        let messages = matches!(
            steps,
            [Step::Field { name, args: None }] if name.text == "_webSocketMessages"
        );
        let (value, ty) = self.steps(value, ty, steps)?;
        let shape = match &ty {
            Type::Dynamic if is_entry && messages => Shape::Messages,
            Type::Object(ObjectKind::Entry) => Shape::Entry,
            Type::Object(ObjectKind::Request) => Shape::Request,
            Type::Object(ObjectKind::Response) => Shape::Response,
            Type::Named(kind) => Shape::Items(*kind),
            Type::List(item) if item.can_be_string() => Shape::Strings,
            ty if ty.can_be_string() => Shape::String,
            _ => {
                return self.error_with_help(
                    span,
                    format!("a pattern cannot search {ty}"),
                    "search a string, a body, a list of headers, `request`, `response` or `entry`",
                );
            }
        };
        Some((value, shape))
    }

    fn intern(&mut self, value: Expr, shape: Shape, path: String) -> usize {
        let targets = &mut self.state.program.targets;
        // Within one shape, the path decides the value.
        let known = targets
            .iter()
            .position(|target| *target.path == *path && target.shape == shape);
        known.unwrap_or_else(|| {
            targets.push(Target {
                value,
                shape,
                path: path.into(),
            });
            targets.len() - 1
        })
    }

    // Paths.

    fn path(&mut self, path: &Path) -> Checked<Typed> {
        self.answer(path.head.span, |checker, probe| {
            let mut items = checker.visible(probe);
            // In a name that is still to be written before `(a or b)`, nothing is called.
            if probe.is_called(path.head.span) {
                items.retain(|item| matches!(item.kind, ItemKind::Rule | ItemKind::Function));
            }
            items
        });
        let (value, ty) = self.head(path)?;
        let consumed = self.consumed_steps(path);
        self.steps(value, ty, &path.steps[consumed..])
    }

    /// How many steps [`Self::head`] uses: one for `extension.function()`.
    fn consumed_steps(&self, path: &Path) -> usize {
        let is_extension = self.local(&path.head.text).is_none()
            && matches!(self.symbol(&path.head.text), Some(Symbol::Extension(_)));
        usize::from(is_extension && path.args.is_none())
    }

    fn head(&mut self, path: &Path) -> Checked<Typed> {
        if let Some(args) = &path.args {
            return self.call(&path.head, args);
        }
        if self.consumed_steps(path) == 1 {
            return self.extension_call(path);
        }
        self.name(&path.head)
    }

    fn local(&self, name: &str) -> Option<usize> {
        self.locals.iter().rposition(|(local, _)| local == name)
    }

    fn symbol(&self, name: &str) -> Option<Symbol> {
        self.state.symbols.get(name).cloned()
    }

    /// A name on its own. The innermost definition wins: loop variables, then sets, then
    /// what the file defines, then what HARK defines.
    fn name(&mut self, name: &Name) -> Checked<Typed> {
        if let Some(index) = self.local(&name.text) {
            return Some((Expr::Local(index), self.locals[index].1.clone()));
        }
        if let Some(index) = self.selects.iter().position(|set| set.0 == name.text) {
            return Some((Expr::Select(index), Type::entries()));
        }
        match self.symbol(&name.text) {
            Some(Symbol::Constant(index, ty)) => return Some((Expr::Constant(index), ty)),
            Some(Symbol::Regex(_)) => {
                return self.error(
                    name.span,
                    format!("`{}` is a regular expression, not a value", name.text),
                );
            }
            Some(symbol) if self.context == Context::Constant => {
                let what = match symbol {
                    Symbol::External(..) => "an external value",
                    Symbol::Rule(..) => "a rule",
                    _ => "an extension",
                };
                return self.error(
                    name.span,
                    format!(
                        "a constant cannot depend on `{}`, which is {what}",
                        name.text
                    ),
                );
            }
            Some(Symbol::External(index, ty)) => return Some((Expr::External(index), ty)),
            Some(Symbol::Rule(index, scope)) => return self.rule_name(name, index, scope),
            Some(Symbol::Extension(_)) => {
                return self.error(
                    name.span,
                    format!("`{0}` is an extension; call `{0}.function()`", name.text),
                );
            }
            None => {}
        }
        self.builtin_name(name)
    }

    fn builtin_name(&mut self, name: &Name) -> Checked<Typed> {
        let page = Type::Object(ObjectKind::Page);
        match (self.context, name.text.as_str()) {
            (Context::Constant, _) => {
                return self.error(
                    name.span,
                    format!("a constant cannot depend on `{}`", name.text),
                );
            }
            (_, "log") => return Some((Expr::Log, Type::Object(ObjectKind::Log))),
            (_, "pages") => return Some((Expr::Pages, Type::list(page))),
            (Context::Page, "page") => return Some((Expr::CurrentPage, page)),
            (Context::Page, "entries") => return Some((Expr::PageEntries, Type::entries())),
            (_, "entries") => return Some((Expr::AllEntries, Type::entries())),
            (Context::Entry, "entry") => return Some((Expr::CurrentEntry, entry_type())),
            (Context::Entry, _) => return self.entry_field(name),
            (Context::Page | Context::Log, _) => {}
        }
        let scope = if self.context == Context::Page {
            "page"
        } else {
            "log"
        };
        if name.text == "page" {
            return self.error_with_help(
                name.span,
                "there is no current page in `log` scope",
                "loop over `pages`, or use `scope: page`",
            );
        }
        let is_entry_name = name.text == "entry"
            || name.text.starts_with('_')
            || schema::field(ObjectKind::Entry, &name.text).is_some();
        if is_entry_name {
            return self.error_with_help(
                name.span,
                format!(
                    "there is no current entry for `{}` in `{scope}` scope",
                    name.text
                ),
                "loop over `entries`, or name a set in `select`",
            );
        }
        self.unknown_name(name)
    }

    /// A field of the current entry, by name alone.
    fn entry_field(&mut self, name: &Name) -> Checked<Typed> {
        if name.text.starts_with('_') {
            let member = Expr::Member(Box::new(Expr::CurrentEntry), name.text.as_str().into());
            return Some((member, Type::Dynamic));
        }
        match schema::field(ObjectKind::Entry, &name.text) {
            Some(field) => Some(read_field(Expr::CurrentEntry, field)),
            None => self.unknown_name(name),
        }
    }

    fn unknown_name(&mut self, name: &Name) -> Checked<Typed> {
        if builtins::function(&name.text).is_some() {
            return self.error(
                name.span,
                format!("`{0}` is a function; call `{0}(...)`", name.text),
            );
        }
        let mut names: Vec<String> = self.locals.iter().map(|(name, _)| name.clone()).collect();
        names.extend(self.selects.iter().map(|(name, _)| name.clone()));
        names.extend(self.state.symbols.keys().cloned());
        // `HashMap` has no order of its own, and the suggestion has to be the same each time.
        names.sort();
        let mut candidates: Vec<&str> = names.iter().map(String::as_str).collect();
        candidates.extend(["log", "pages", "entries"]);
        if self.context == Context::Entry {
            let fields = schema::fields(ObjectKind::Entry);
            candidates.extend(fields.iter().map(|field| field.name));
        }
        self.unknown("name", name, candidates)
    }

    fn rule_name(&mut self, name: &Name, index: usize, scope: Scope) -> Checked<Typed> {
        self.refer_to(index);
        let has_item = match scope {
            Scope::Entry => self.context == Context::Entry,
            Scope::Page => self.context == Context::Page,
            Scope::Log => self.context != Context::Entry,
        };
        if has_item {
            return Some((Expr::Rule(index), Type::Bool));
        }
        let text = &name.text;
        match (scope, self.context) {
            (Scope::Entry, _) => self.error_with_help(
                name.span,
                format!("`{text}` tests an entry, and there is no current entry here"),
                format!("say which entry with `{text}(e)`"),
            ),
            (Scope::Page, Context::Log) => self.error_with_help(
                name.span,
                format!("`{text}` tests a page, and there is no current page here"),
                format!("say which page with `{text}(p)`"),
            ),
            _ => self.error(
                name.span,
                format!("an entry rule or predicate cannot refer to `{text}`, a {scope} rule"),
            ),
        }
    }

    fn refer_to(&mut self, rule: usize) {
        let depth = self.state.reference_depths.get(rule).copied();
        self.reference_depth = self.reference_depth.max(depth.unwrap_or(0) + 1);
    }

    fn steps(&mut self, mut value: Expr, mut ty: Type, steps: &[Step]) -> Checked<Typed> {
        for step in steps {
            if let Step::Field { name, .. } = step {
                self.answer(name.span, |_, _| cursor::members(&ty));
            }
            (value, ty) = match step {
                Step::Field { name, args: None } => self.field(value, &ty, name)?,
                Step::Field {
                    name,
                    args: Some(args),
                } => self.method(value, &ty, name, args)?,
                Step::Index(index) => self.index(value, ty, index)?,
            };
        }
        Some((value, ty))
    }

    fn field(&mut self, value: Expr, ty: &Type, name: &Name) -> Checked<Typed> {
        let text = name.text.as_str();
        let value = Box::new(value);
        match ty {
            Type::Dynamic => Some((Expr::Member(value, text.into()), Type::Dynamic)),
            Type::Object(kind) if text.starts_with('_') && *kind != ObjectKind::Jwt => {
                Some((Expr::Member(value, text.into()), Type::Dynamic))
            }
            Type::Object(kind) => {
                if let Some(field) = schema::field(*kind, text) {
                    return Some(read_field(*value, field));
                }
                let fields = schema::fields(*kind).iter().map(|field| field.name);
                self.unknown(&format!("{} field", kind.name()), name, fields.collect())
            }
            Type::Url => {
                let (part, ty) = self.part("URL", URL_PARTS, name)?;
                Some((Expr::UrlPart(value, part), ty))
            }
            Type::Time => {
                let (part, ty) = self.part("time", TIME_PARTS, name)?;
                Some((Expr::TimePart(value, part), ty))
            }
            Type::Body => {
                let (part, ty) = self.part("body", BODY_PARTS, name)?;
                Some((Expr::BodyPart(value, part), ty))
            }
            Type::Named(_) => self.error_with_help(
                name.span,
                format!("{ty} has no field `{text}`"),
                format!("look up an item by name with `[\"{text}\"]`"),
            ),
            Type::String if URL_PARTS.iter().any(|part| part.0 == text) => self.error_with_help(
                name.span,
                format!("a string has no field `{text}`"),
                "turn the string into a URL with `url(...)`",
            ),
            _ => self.error(name.span, format!("{ty} has no field `{text}`")),
        }
    }

    /// Finds a part of a URL, time or body by name.
    fn part<P: Copy>(
        &mut self,
        whole: &str,
        parts: &[schema::Part<P>],
        name: &Name,
    ) -> Checked<(P, Type)> {
        if let Some(&(_, part, ty, _)) = parts.iter().find(|part| part.0 == name.text) {
            return Some((part, ty.into()));
        }
        let names = parts.iter().map(|part| part.0).collect();
        self.unknown(&format!("part of a {whole}"), name, names)
    }

    fn method(&mut self, value: Expr, ty: &Type, name: &Name, args: &[Ast]) -> Checked<Typed> {
        let Type::Named(_) = ty else {
            self.look_into(args);
            return self.error(name.span, format!("{ty} has no function `{}`", name.text));
        };
        let build = match name.text.as_str() {
            "has" => Expr::Has,
            "all" => Expr::All,
            _ => {
                self.look_into(args);
                return self.unknown("list function", name, vec!["has", "all"]);
            }
        };
        let [arg] = args else {
            self.look_into(args);
            return self.error(name.span, format!("`{}` takes one name", name.text));
        };
        let (arg_expr, arg_ty) = self.expr(arg)?;
        if !arg_ty.can_be_string() {
            return self.error(arg.span, format!("expected a name, found {arg_ty}"));
        }
        let returns = if name.text == "has" {
            Type::Bool
        } else {
            Type::list(Type::String)
        };
        Some((build(Box::new(value), Box::new(arg_expr)), returns))
    }

    fn index(&mut self, value: Expr, ty: Type, index: &Ast) -> Checked<Typed> {
        if let Type::Object(_) = ty {
            // `entry["_my-field"]`, for names that cannot follow a dot.
            let ExprKind::Str(name) = &index.kind else {
                return self.error(
                    index.span,
                    format!("{ty} is indexed by a field name in quotes"),
                );
            };
            let name = Name {
                text: String::from_utf8_lossy(name).into_owned(),
                span: index.span,
            };
            return self.field(value, &ty, &name);
        }
        let (index_expr, index_ty) = self.expr(index)?;
        let by_number = index_ty.can_be(&Type::Number);
        let by_name = index_ty.can_be_string();
        let result = match ty {
            Type::List(item) if by_number => *item,
            Type::Dynamic if by_number || by_name => Type::Dynamic,
            Type::Named(_) if by_number && by_name => Type::Dynamic,
            Type::Named(kind) if by_number => Type::Object(kind.item()),
            Type::Named(kind) if by_name => {
                self.warn_about_set_cookie(kind, index);
                Type::String
            }
            Type::List(_) | Type::Named(_) | Type::Dynamic => {
                return self.error(index.span, format!("{ty} cannot be indexed by {index_ty}"));
            }
            ty => return self.error(index.span, format!("{ty} cannot be indexed")),
        };
        Some((Expr::Index(Box::new(value), Box::new(index_expr)), result))
    }

    fn warn_about_set_cookie(&mut self, kind: NamedKind, index: &Ast) {
        let ExprKind::Str(name) = &index.kind else {
            return;
        };
        if kind == NamedKind::Headers && name.eq_ignore_ascii_case(b"set-cookie") {
            self.report(
                Diagnostic::warning(index.span, "this sees only the first `set-cookie` header")
                    .with_help("use `.all(\"set-cookie\")`, or `response.cookies`"),
            );
        }
    }

    // Calls.

    fn call(&mut self, name: &Name, args: &[Ast]) -> Checked<Typed> {
        if let Some(Symbol::Rule(index, scope)) = self.symbol(&name.text) {
            return self.rule_call(name, index, scope, args);
        }
        let Some(signature) = builtins::function(&name.text) else {
            self.look_into(args);
            let names = builtins::FUNCTIONS.iter().map(|function| function.name);
            return self.unknown("function", name, names.collect());
        };
        if args.len() != signature.params.len() {
            return self.wrong_count(name, signature.params.len(), args);
        }
        if signature.function == Function::Extract {
            return self.extract(args);
        }
        let mut exprs = Vec::with_capacity(args.len());
        let mut first = None;
        let checked: Vec<_> = args.iter().map(|arg| self.expr(arg)).collect();
        for ((arg, param), checked) in args.iter().zip(signature.params).zip(checked) {
            let (expr, ty) = checked?;
            if !param.accepts(&ty) {
                return self.wrong_argument(signature, *param, arg, &ty);
            }
            exprs.push(expr);
            first.get_or_insert(ty);
        }
        self.warn_about_literals(signature.function, args);
        let returns = signature.returns.resolve(first.as_ref());
        Some((Expr::Call(signature.function, exprs), returns))
    }

    fn wrong_count(&mut self, name: &Name, wanted: usize, args: &[Ast]) -> Checked<Typed> {
        self.look_into(args);
        let found = args.len();
        let plural = if wanted == 1 { "" } else { "s" };
        self.error(
            name.span,
            format!(
                "`{}` takes {wanted} argument{plural}, not {found}",
                name.text
            ),
        )
    }

    fn wrong_argument(
        &mut self,
        signature: &Signature,
        param: Param,
        arg: &Ast,
        ty: &Type,
    ) -> Checked<Typed> {
        let name = signature.name;
        let message = format!("`{name}` needs {}, but this is {ty}", param.describe());
        if signature.function == Function::Len && matches!(ty, Type::List(_) | Type::Named(_)) {
            return self.error_with_help(arg.span, message, "count items with `count(...)`");
        }
        self.error(arg.span, message)
    }

    fn extract(&mut self, args: &[Ast]) -> Checked<Typed> {
        let [text, regex, group] = args else {
            return None;
        };
        let (text_expr, ty) = self.expr(text)?;
        if !ty.can_be_string() {
            return self.error(
                text.span,
                format!("`extract` needs a string, but this is {ty}"),
            );
        }
        let regex_index = self.regex(regex, "`extract` needs a regular expression")?;
        let group_expr = self.number(group)?;
        let groups = self.state.program.regexes[regex_index].captures_len();
        if let Expr::Int(wanted) = group_expr {
            if usize::try_from(wanted).map_or(true, |wanted| wanted >= groups) {
                self.report(Diagnostic::warning(
                    group.span,
                    format!("the expression has no group {wanted}, so this is always undefined"),
                ));
            }
        }
        let expr = Expr::Extract(Box::new(text_expr), regex_index, Box::new(group_expr));
        Some((expr, Type::String))
    }

    /// Warns about a literal argument that can only ever give `undefined`.
    fn warn_about_literals(&mut self, function: Function, args: &[Ast]) {
        let (arg, what, is_valid): (_, _, fn(&[u8]) -> bool) = match function {
            Function::InCidr => (args.get(1), "network", is_network),
            Function::DateTime => (args.first(), "ISO 8601 time", |text| {
                Time::parse(text).is_some()
            }),
            Function::JsonPath => (args.get(1), "JSONPath query", |text| {
                std::str::from_utf8(text).is_ok_and(|text| JsonPath::parse(text).is_some())
            }),
            _ => return,
        };
        let items = match arg {
            Some(Ast {
                kind: ExprKind::List(items),
                ..
            }) => items.as_slice(),
            Some(arg) => std::slice::from_ref(arg),
            None => &[],
        };
        for item in items {
            if let ExprKind::Str(text) = &item.kind {
                if !is_valid(text) {
                    self.report(Diagnostic::warning(
                        item.span,
                        format!("this is not a valid {what}, so the result is always undefined"),
                    ));
                }
            }
        }
    }

    fn rule_call(
        &mut self,
        name: &Name,
        index: usize,
        scope: Scope,
        args: &[Ast],
    ) -> Checked<Typed> {
        self.refer_to(index);
        let wanted = match scope {
            Scope::Entry => entry_type(),
            Scope::Page if self.context != Context::Entry => Type::Object(ObjectKind::Page),
            Scope::Log if self.context != Context::Entry => {
                return self.error(
                    name.span,
                    format!(
                        "`{}` tests the whole log, so it takes no argument",
                        name.text
                    ),
                );
            }
            Scope::Page | Scope::Log => return self.rule_name(name, index, scope),
        };
        let [arg] = args else {
            return self.wrong_count(name, 1, args);
        };
        let (expr, ty) = self.expr(arg)?;
        if ty != wanted {
            return self.error(arg.span, format!("expected {wanted}, found {ty}"));
        }
        Some((Expr::RuleOf(index, Box::new(expr)), Type::Bool))
    }

    fn extension_call(&mut self, path: &Path) -> Checked<Typed> {
        let Some(Symbol::Extension(extension)) = self.symbol(&path.head.text) else {
            return None;
        };
        if self.context == Context::Constant {
            return self.error(path.span, "a constant cannot depend on an extension");
        }
        let extensions = self.extensions;
        let extension = &extensions[extension];
        if let Some(Step::Field { name, .. }) = path.steps.first() {
            let functions = extension.functions.iter();
            self.answer(name.span, |_, _| {
                functions.map(Item::extension_function).collect()
            });
        }
        let Some(Step::Field {
            name,
            args: Some(args),
        }) = path.steps.first()
        else {
            return self.error(
                path.head.span,
                format!(
                    "`{0}` is an extension; call `{0}.function()`",
                    extension.name
                ),
            );
        };
        let functions = &extension.functions;
        let Some(function) = functions.iter().find(|function| function.name == name.text) else {
            self.look_into(args);
            let names = functions.iter().map(|function| function.name.as_str());
            return self.unknown(
                &format!("function of `{}`", extension.name),
                name,
                names.collect(),
            );
        };
        if args.len() != function.params.len() {
            return self.wrong_count(name, function.params.len(), args);
        }
        let mut exprs = Vec::with_capacity(args.len());
        for (arg, param) in args.iter().zip(&function.params) {
            let (expr, ty) = self.expr(arg)?;
            if !ty.can_be(param) {
                return self.error(arg.span, format!("expected {param}, found {ty}"));
            }
            exprs.push(expr);
        }
        let key = (extension.name.clone(), function.name.clone());
        let known = &mut self.state.program.extension_functions;
        let index = known.iter().position(|known| *known == key);
        let index = index.unwrap_or_else(|| {
            known.push(key);
            known.len() - 1
        });
        Some((Expr::CallExtension(index, exprs), function.returns.clone()))
    }
}

/// Where all of a pattern's definition is.
fn pattern_span(pattern: &ast::Pattern) -> Span {
    let kind = match &pattern.kind {
        PatternKind::Text(text) => text.span,
        PatternKind::Regex(regex) => regex.span,
        PatternKind::Hex(_, span) => *span,
    };
    let modifiers = pattern.modifiers.iter().map(|(_, span)| *span);
    let targets = pattern.targets.iter().map(|path| path.span);
    modifiers
        .chain(targets)
        .fold(pattern.name.span.to(kind), Span::to)
}

fn entry_type() -> Type {
    Type::Object(ObjectKind::Entry)
}

fn read_field(object: Expr, field: &'static Field) -> Typed {
    (Expr::Field(Box::new(object), field), field.ty.into())
}

const fn number(value: Number) -> Expr {
    match value {
        Number::Int(value) => Expr::Int(value),
        Number::Float(value) => Expr::Float(value),
    }
}

fn arith_type(op: ArithOp, left: &Type, right: &Type) -> Option<Type> {
    use Type::{Dynamic, Number, String, Time};
    Some(match (op, left, right) {
        (ArithOp::Mul | ArithOp::Div, _, _) => {
            if !left.can_be(&Number) || !right.can_be(&Number) {
                return None;
            }
            Number
        }
        (_, Number, Number) | (ArithOp::Sub, Time, Time) => Number,
        (ArithOp::Add | ArithOp::Sub, Time, Number) | (ArithOp::Add, Number, Time) => Time,
        (ArithOp::Add, _, _) if left.is_string() && right.is_string() => String,
        // Two times cannot be added, so with a time the other side has to be a number.
        (ArithOp::Add, Dynamic, Time) | (ArithOp::Add, Time, Dynamic) => Time,
        (_, Dynamic, other) | (_, other, Dynamic) => {
            let fits = matches!(other, Number | Time | Dynamic)
                || (op == ArithOp::Add && other.is_string());
            return fits.then_some(Dynamic);
        }
        _ => return None,
    })
}

/// Whether a step gives the same thing wherever it is written.
fn is_fixed_step(step: &Step) -> bool {
    let is_literal = |ast: &Ast| match &ast.kind {
        ExprKind::Str(_) | ExprKind::Number(_) => true,
        ExprKind::Neg(inner) => matches!(inner.kind, ExprKind::Number(_)),
        _ => false,
    };
    match step {
        Step::Field { args, .. } => args.iter().flatten().all(is_literal),
        Step::Index(index) => is_literal(index),
    }
}

/// The path that reports use for a target: how a rule would write it for the current
/// entry, leaving out the name of a list that is searched item by item.
fn target_path(path: &Path, prefix: bool) -> String {
    let mut out = String::new();
    if !prefix {
        out.push_str(&path.head.text);
    }
    for (at, step) in path.steps.iter().enumerate() {
        match step {
            Step::Field { name, args } => {
                if !out.is_empty() {
                    out.push('.');
                }
                out.push_str(&name.text);
                if let Some(args) = args {
                    let args: Vec<String> = args.iter().map(literal_text).collect();
                    out.push_str(&format!("({})", args.join(", ")));
                }
            }
            Step::Index(index) => {
                // Not part of the path when it selects items to search; see `Shape::Values`.
                let last = at + 1 == path.steps.len();
                if last && matches!(index.kind, ExprKind::Str(_)) {
                    break;
                }
                out.push_str(&format!("[{}]", literal_text(index)));
            }
        }
    }
    if out.is_empty() {
        out.push_str("entry");
    }
    out
}

fn literal_text(ast: &Ast) -> String {
    match &ast.kind {
        ExprKind::Str(text) => format!("{:?}", String::from_utf8_lossy(text)),
        ExprKind::Number(Number::Int(value)) => value.to_string(),
        ExprKind::Number(Number::Float(value)) => value.to_string(),
        ExprKind::Neg(inner) => format!("-{}", literal_text(inner)),
        _ => String::new(),
    }
}

/// Whether the text is an address, or an address and a prefix length.
fn is_network(text: &[u8]) -> bool {
    let slash = text.iter().position(|&b| b == b'/');
    let (address, prefix) = slash.map_or((text, None), |at| (&text[..at], Some(&text[at + 1..])));
    let Some(address) = parse_ip(address) else {
        return false;
    };
    let longest = if address.is_ipv4() { 32 } else { 128 };
    prefix.is_none_or(|prefix| {
        std::str::from_utf8(prefix)
            .ok()
            .and_then(|prefix| prefix.parse::<u32>().ok())
            .is_some_and(|prefix| prefix <= longest)
    })
}
