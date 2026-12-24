//! Runs every rule over a file, and remembers what more than one of them needs.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use hark_compiler::program::{Expr, ExternalType, Program, Scope};
use hark_har::Har;
use hark_har::json::Json;
use hark_har::schema::ObjectKind;

use crate::eval::Run;
use crate::limits::{Limit, Limits};
use crate::report::{Match, Meta, PatternMatch, Report, RuleError, matched_text};
use crate::search::{Buffer, Buffers, Hit, find};
use crate::value::{Object, Value};

/// A function that the host adds. Its arguments are never [`Value::Undefined`].
pub type HostFunction = Arc<dyn Fn(&[Value]) -> Value + Send + Sync>;

/// Host functions, by extension name and function name.
pub type HostFunctions = HashMap<(String, String), HostFunction>;

/// Why a scanner could not be set up.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// The rules call a function that the host did not supply.
    #[error("the host does not supply `{0}.{1}()`")]
    MissingFunction(String, String),

    /// The rules declare no external value of this name.
    #[error("no rule file declares an external value named `{0}`")]
    UnknownExternal(String),

    /// The external value was declared with another type.
    #[error("external value `{name}` must be a {expected}")]
    ExternalType {
        /// The value's name.
        name: String,

        /// The type it was declared with.
        expected: ExternalType,
    },
}

/// Scans HAR files with a set of rules.
pub struct Scanner<'p> {
    program: &'p Program,
    limits: Limits,
    redact_all: bool,
    functions: Vec<HostFunction>,
    externals: Vec<Option<Value>>,
}

impl std::fmt::Debug for Scanner<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Scanner")
            .field("limits", &self.limits)
            .field("redact_all", &self.redact_all)
            .field("externals", &self.externals)
            .finish_non_exhaustive()
    }
}

impl<'p> Scanner<'p> {
    /// Creates a scanner for rules that import no extensions.
    ///
    /// # Errors
    ///
    /// Returns an error if the rules call a host function.
    pub fn new(program: &'p Program) -> Result<Self, Error> {
        Self::with_functions(program, &HostFunctions::new())
    }

    /// Creates a scanner for rules that call host functions.
    ///
    /// # Errors
    ///
    /// Returns an error if the rules call a function that is not in `functions`.
    pub fn with_functions(program: &'p Program, functions: &HostFunctions) -> Result<Self, Error> {
        let functions = program.extension_functions.iter().map(|key| {
            let function = functions.get(key).cloned();
            function.ok_or_else(|| Error::MissingFunction(key.0.clone(), key.1.clone()))
        });
        Ok(Self {
            program,
            limits: Limits::default(),
            redact_all: false,
            functions: functions.collect::<Result<_, _>>()?,
            externals: vec![None; program.externals.len()],
        })
    }

    /// Sets the limits.
    #[must_use]
    pub const fn limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Sets whether to report every pattern's matches as hashes, as if each had the
    /// `redact` modifier.
    #[must_use]
    pub const fn redact_all(mut self, redact_all: bool) -> Self {
        self.redact_all = redact_all;
        self
    }

    /// Supplies an external value.
    ///
    /// # Errors
    ///
    /// Returns an error if the rules do not declare the value, or declare it with another
    /// type.
    pub fn external(&mut self, name: &str, value: impl Into<Value>) -> Result<(), Error> {
        let value = value.into();
        let declared = &self.program.externals;
        let index = declared
            .iter()
            .position(|external| external.name == name)
            .ok_or_else(|| Error::UnknownExternal(name.to_owned()))?;
        let expected = declared[index].ty;
        let fits = match expected {
            ExternalType::String => value.as_text().is_some(),
            ExternalType::Number => value.as_f64().is_some(),
            ExternalType::Bool => value.as_bool().is_some(),
            ExternalType::List => value.list_len().is_some(),
        };
        if !fits {
            return Err(Error::ExternalType {
                name: name.to_owned(),
                expected,
            });
        }
        self.externals[index] = Some(value);
        Ok(())
    }

    /// Runs every rule over a file.
    #[must_use]
    pub fn scan(&self, har: &Har) -> Report {
        let mut scan = Scan::new(self, har);
        let mut report = Report::default();
        for scope in [Scope::Entry, Scope::Page, Scope::Log] {
            for item in 0..scan.items(scope) {
                scan.run_item(scope, item, self.redact_all, &mut report);
                // A page's or the log's rules are likely to need the same entries again,
                // but an entry's are done with it.
                if scope == Scope::Entry {
                    scan.forget_searches();
                }
            }
        }
        report
    }
}

/// Whether the other rules of a scope are evaluated on an item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// The global rules have not all been evaluated yet.
    Undecided,

    /// Every global rule is true.
    Open,

    /// A global rule is false.
    Closed,

    /// A global rule could not be decided.
    Error(Limit),
}

/// What a rule came to on one item, once it has been evaluated.
type Outcome = Option<Result<bool, Limit>>;

/// Identifies a search: rule, pattern, target and entry. The target is `None` for all of
/// the pattern's own.
type SearchKey = (usize, usize, Option<usize>, usize);

/// The state of scanning one file.
pub(crate) struct Scan<'a> {
    pub(crate) program: &'a Program,
    pub(crate) har: &'a Har,
    pub(crate) limits: Limits,
    pub(crate) functions: &'a [HostFunction],
    pub(crate) constants: Vec<Result<Value, Limit>>,
    pub(crate) externals: Vec<Result<Value, Limit>>,

    /// Every entry, as a list.
    pub(crate) entries: Value,

    /// Every page, as a list.
    pub(crate) pages: Value,

    /// Bodies parsed as JSON, by entry and by whether it is the response's.
    pub(crate) json: HashMap<(usize, bool), Result<Option<Json>, Limit>>,

    /// By rule and item.
    outcomes: Vec<Vec<Outcome>>,

    /// By scope and item.
    gates: [Vec<Gate>; 3],

    hits: HashMap<SearchKey, Rc<Vec<Hit>>>,

    /// By target and entry.
    buffers: HashMap<(usize, usize), Rc<Vec<Rc<Buffer>>>>,
}

impl<'a> Scan<'a> {
    fn new(scanner: &'a Scanner<'_>, har: &'a Har) -> Self {
        let program = scanner.program;
        let entry_count = har.entries().len();
        let page_count = har.pages().len();
        let mut scan = Self {
            program,
            har,
            limits: scanner.limits,
            functions: &scanner.functions,
            constants: Vec::with_capacity(program.constants.len()),
            externals: Vec::with_capacity(program.externals.len()),
            entries: Value::Undefined,
            pages: Value::Undefined,
            json: HashMap::new(),
            outcomes: Vec::new(),
            gates: [
                vec![Gate::Undecided; entry_count],
                vec![Gate::Undecided; page_count],
                vec![Gate::Undecided],
            ],
            hits: HashMap::new(),
            buffers: HashMap::new(),
        };
        scan.entries = Value::list((0..entry_count).map(|entry| scan.entry(entry)).collect());
        scan.pages = Value::list((0..page_count).map(|page| scan.page(page)).collect());
        let outcomes = program
            .rules
            .iter()
            .map(|rule| vec![None; scan.items(rule.scope)]);
        scan.outcomes = outcomes.collect();
        for constant in &program.constants {
            let value = Run::new(&mut scan).eval(constant);
            scan.constants.push(value);
        }
        for (external, supplied) in program.externals.iter().zip(&scanner.externals) {
            let value = match (supplied, &external.default) {
                (Some(value), _) => Ok(value.clone()),
                (None, Some(default)) => Run::new(&mut scan).eval(default),
                (None, None) => Ok(Value::Undefined),
            };
            scan.externals.push(value);
        }
        scan
    }

    fn items(&self, scope: Scope) -> usize {
        match scope {
            Scope::Entry => self.har.entries().len(),
            Scope::Page => self.har.pages().len(),
            Scope::Log => 1,
        }
    }

    pub(crate) fn entry(&self, index: usize) -> Value {
        Value::Object(Object {
            kind: ObjectKind::Entry,
            owner: index,
            map: Arc::clone(&self.har.entries()[index].json),
        })
    }

    pub(crate) fn page(&self, index: usize) -> Value {
        Value::Object(Object {
            kind: ObjectKind::Page,
            owner: index,
            map: Arc::clone(&self.har.pages()[index].json),
        })
    }

    pub(crate) fn page_entries(&self, page: usize) -> Value {
        let entries = &self.har.pages()[page].entries;
        Value::list(entries.iter().map(|&entry| self.entry(entry)).collect())
    }

    /// The entries that a rule can see when it runs on `item`.
    pub(crate) fn entries_in_scope(&self, rule: usize, item: usize) -> Vec<usize> {
        match self.program.rules[rule].scope {
            Scope::Entry => vec![item],
            Scope::Page => self.har.pages()[item].entries.clone(),
            Scope::Log => (0..self.har.entries().len()).collect(),
        }
    }

    // Rules.

    fn run_item(&mut self, scope: Scope, item: usize, redact_all: bool, report: &mut Report) {
        let mut gate = Gate::Open;
        for (index, rule) in self.program.rules.iter().enumerate() {
            if rule.global && rule.scope == scope && gate == Gate::Open {
                gate = match self.report_rule(index, item, redact_all, report) {
                    Ok(true) => Gate::Open,
                    Ok(false) => Gate::Closed,
                    Err(limit) => Gate::Error(limit),
                };
            }
        }
        self.gates[scope as usize][item] = gate;
        if gate == Gate::Open {
            for (index, rule) in self.program.rules.iter().enumerate() {
                if !rule.global && rule.scope == scope {
                    // An error is in the report already.
                    let _ = self.report_rule(index, item, redact_all, report);
                }
            }
        }
    }

    fn report_rule(
        &mut self,
        index: usize,
        item: usize,
        redact_all: bool,
        report: &mut Report,
    ) -> Result<bool, Limit> {
        let rule = &self.program.rules[index];
        let mut result = self.evaluate(index, item);
        if let (Ok((true, entries)), false) = (&mut result, rule.private) {
            match self.pattern_matches(index, item, redact_all) {
                Ok(matches) => {
                    let page = (rule.scope == Scope::Page)
                        .then(|| self.har.pages()[item].json.get("id")?.as_str())
                        .flatten();
                    report.matches.push(Match {
                        rule: rule.name.clone(),
                        scope: rule.scope,
                        tags: rule.tags.clone(),
                        meta: Meta(rule.meta.clone()),
                        entries: std::mem::take(entries),
                        page: page.map(|id| String::from_utf8_lossy(id).into_owned()),
                        matches,
                    });
                }
                Err(limit) => {
                    self.outcomes[index][item] = Some(Err(limit));
                    result = Err(limit);
                }
            }
        }
        // A rule that uses a private one reports the error itself, but nothing would show
        // that a private global rule stopped the others.
        if let (Err(limit), true) = (&result, rule.global || !rule.private) {
            report.errors.push(RuleError {
                rule: rule.name.clone(),
                scope: rule.scope,
                item,
                limit: *limit,
            });
        }
        result.map(|(matched, _)| matched)
    }

    /// Whether a rule matches an item, and the entries that made it.
    fn evaluate(&mut self, index: usize, item: usize) -> Result<(bool, Vec<usize>), Limit> {
        let rule = &self.program.rules[index];
        if rule.scope == Scope::Entry {
            // The entry itself is all the evidence there is.
            let known = self.outcomes[index][item];
            let outcome = known.unwrap_or_else(|| self.evaluate_afresh(index, item).map(|r| r.0));
            return outcome.map(|matched| (matched, vec![item]));
        }
        self.evaluate_afresh(index, item)
    }

    fn evaluate_afresh(&mut self, index: usize, item: usize) -> Result<(bool, Vec<usize>), Limit> {
        let rule = &self.program.rules[index];
        let result = if rule.loop_nesting > self.limits.loop_nesting {
            Err(Limit::LoopNesting)
        } else {
            Run::of_rule(self, index, rule, item).condition(&rule.condition)
        };
        let outcome = match &result {
            Ok((matched, _)) => Ok(*matched),
            Err(limit) => Err(*limit),
        };
        self.outcomes[index][item] = Some(outcome);
        result
    }

    /// Whether a rule matches an item, for another rule that refers to it.
    ///
    /// A rule that a global rule kept from being evaluated does not match.
    pub(crate) fn rule_matches(&mut self, index: usize, item: usize) -> Result<bool, Limit> {
        let rule = &self.program.rules[index];
        let known = self.outcomes[index][item];
        if let (true, Some(outcome)) = (rule.global, known) {
            return outcome;
        }
        match self.gates[rule.scope as usize][item] {
            Gate::Closed => Ok(false),
            Gate::Error(limit) => Err(limit),
            Gate::Open | Gate::Undecided => match known {
                Some(outcome) => outcome,
                None => self.evaluate_afresh(index, item).map(|result| result.0),
            },
        }
    }

    // Patterns.

    fn pattern_matches(
        &mut self,
        index: usize,
        item: usize,
        redact_all: bool,
    ) -> Result<Vec<PatternMatch>, Limit> {
        let rule = &self.program.rules[index];
        let mut matches = Vec::new();
        for (at, pattern) in rule.patterns.iter().enumerate() {
            if pattern.private {
                continue;
            }
            for entry in self.entries_in_scope(index, item) {
                for hit in self.own_hits(index, at, entry)?.iter() {
                    let redact = redact_all || pattern.redact;
                    let (text, text_encoding) = matched_text(hit.bytes(), redact);
                    matches.push(PatternMatch {
                        pattern: pattern.name.clone(),
                        entry: hit.buffer.entry,
                        target: hit.buffer.name.to_string(),
                        offset: hit.start,
                        length: hit.len,
                        text,
                        text_encoding,
                    });
                }
            }
        }
        Ok(matches)
    }

    /// The matches of a pattern in its own targets, in one entry.
    pub(crate) fn own_hits(
        &mut self,
        rule: usize,
        pattern: usize,
        entry: usize,
    ) -> Result<Rc<Vec<Hit>>, Limit> {
        let targets = &self.program.rules[rule].patterns[pattern].targets;
        if let [target] = targets.as_slice() {
            return self.target_hits(rule, pattern, *target, entry);
        }
        let key = (rule, pattern, None, entry);
        if let Some(hits) = self.hits.get(&key) {
            return Ok(Rc::clone(hits));
        }
        let mut all = Vec::new();
        for &target in targets {
            let hits = self.target_hits(rule, pattern, target, entry)?;
            all.extend(hits.iter().cloned());
        }
        if all.len() > self.limits.matches {
            return Err(Limit::Matches);
        }
        let all = Rc::new(all);
        self.hits.insert(key, Rc::clone(&all));
        Ok(all)
    }

    /// The matches of a pattern in one target, in one entry.
    pub(crate) fn target_hits(
        &mut self,
        rule: usize,
        pattern: usize,
        target: usize,
        entry: usize,
    ) -> Result<Rc<Vec<Hit>>, Limit> {
        let key = (rule, pattern, Some(target), entry);
        if let Some(hits) = self.hits.get(&key) {
            return Ok(Rc::clone(hits));
        }
        let buffers = self.target_buffers(target, entry)?;
        let pattern = &self.program.rules[rule].patterns[pattern];
        let hits = Rc::new(find(pattern, &buffers, &self.limits)?);
        self.hits.insert(key, Rc::clone(&hits));
        Ok(hits)
    }

    fn target_buffers(&mut self, index: usize, entry: usize) -> Result<Rc<Vec<Rc<Buffer>>>, Limit> {
        if let Some(buffers) = self.buffers.get(&(index, entry)) {
            return Ok(Rc::clone(buffers));
        }
        let target = &self.program.targets[index];
        let value = match &target.value {
            Expr::CurrentEntry => self.entry(entry),
            value => Run::new(self).on_entry(entry).eval(value)?,
        };
        let entries = self.har.entries();
        let limits = &self.limits;
        let buffers = Buffers::of(entries, entry, &value, &target.shape, &target.path, limits)?;
        let buffers = Rc::new(buffers);
        self.buffers.insert((index, entry), Rc::clone(&buffers));
        Ok(buffers)
    }

    fn forget_searches(&mut self) {
        self.hits.clear();
        self.buffers.clear();
        self.json.clear();
    }
}
