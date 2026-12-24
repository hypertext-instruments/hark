//! JavaScript bindings for HARK. See the README for how to use the package.
//!
//! Values cross over as JSON, so what JavaScript gets are plain objects. `types.ts` is their
//! definition for TypeScript, and MUST match the structures here.

#![expect(
    clippy::missing_errors_doc,
    reason = "the documentation is for JavaScript, where a function throws"
)]

use std::collections::BTreeMap;
use std::io;

use hark::{
    Compiler, Diagnostic, Har, Limit, Limits, Match, Rejected, RuleError, SourceMap, Span, Value,
};
use js_sys::{Error, Function, JSON, Reflect, Uint8Array};
use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

#[wasm_bindgen(typescript_custom_section)]
const TYPES: &str = include_str!("types.ts");

#[wasm_bindgen]
extern "C" {
    /// `CompileOptions` in `types.ts`.
    #[wasm_bindgen(typescript_type = "CompileOptions")]
    pub type CompileOptions;

    /// `ScanOptions` in `types.ts`.
    #[wasm_bindgen(typescript_type = "ScanOptions")]
    pub type ScanOptions;

    /// The bytes or text of a HAR file.
    #[wasm_bindgen(typescript_type = "string | Uint8Array | ArrayBuffer")]
    pub type HarSource;

    /// `Diagnostic[]` in `types.ts`.
    #[wasm_bindgen(typescript_type = "Diagnostic[]")]
    pub type Diagnostics;

    /// `External[]` in `types.ts`.
    #[wasm_bindgen(typescript_type = "External[]")]
    pub type Externals;

    /// `Report` in `types.ts`.
    #[wasm_bindgen(typescript_type = "Report")]
    pub type Report;
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct CompileFields {
    name: Option<String>,
    max_include_depth: Option<usize>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct ScanFields {
    #[serde(default)]
    externals: BTreeMap<String, serde_json::Value>,
    redact_all: Option<bool>,
    #[serde(default)]
    limits: LimitFields,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct LimitFields {
    body_bytes: Option<usize>,
    matches: Option<usize>,
    steps: Option<u64>,
    loop_nesting: Option<usize>,
    json_nesting: Option<usize>,
}

impl From<LimitFields> for Limits {
    fn from(fields: LimitFields) -> Self {
        let default = Self::default();
        Self {
            body_bytes: fields.body_bytes.unwrap_or(default.body_bytes),
            matches: fields.matches.unwrap_or(default.matches),
            steps: fields.steps.unwrap_or(default.steps),
            loop_nesting: fields.loop_nesting.unwrap_or(default.loop_nesting),
            json_nesting: fields.json_nesting.unwrap_or(default.json_nesting),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DiagnosticFields<'a> {
    severity: String,
    message: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    help: Option<&'a str>,
    file: &'a str,
    line: usize,
    column: usize,
    end_line: usize,
    end_column: usize,
    text: String,
}

#[derive(Serialize)]
struct ExternalFields<'a> {
    name: &'a str,
    #[serde(rename = "type")]
    ty: String,
}

#[derive(Serialize)]
struct ReportFields<'a> {
    matches: &'a [Match],
    errors: Vec<RuleErrorFields<'a>>,
    warnings: Vec<WarningFields>,
}

#[derive(Serialize)]
struct RuleErrorFields<'a> {
    rule: &'a str,
    scope: String,
    item: usize,
    limit: &'static str,
    message: String,
}

#[derive(Serialize)]
struct WarningFields {
    entry: usize,
    message: &'static str,
}

/// Compiled rules.
#[wasm_bindgen]
#[derive(Debug)]
pub struct Rules(hark::Rules);

/// Compiles rules. Throws `RuleErrors` if they have errors.
#[wasm_bindgen]
pub fn compile(rules: &str, options: Option<CompileOptions>) -> Result<Rules, JsValue> {
    let options = options.map_or(JsValue::UNDEFINED, Into::into);
    // JSON leaves a function out.
    let fields: CompileFields = from_js(&options, "options")?;
    let include = if options.is_object() {
        Reflect::get(&options, &"include".into())?
    } else {
        JsValue::UNDEFINED
    };
    let include = match include.dyn_into::<Function>() {
        Ok(function) => Some(function),
        Err(other) if other.is_null() || other.is_undefined() => None,
        Err(_) => return Err(type_error("options: `include` must be a function")),
    };
    let load = |path: &str| {
        let include = include
            .as_ref()
            .ok_or_else(|| io::Error::other("no `include` option was given"))?;
        let text = include.call1(&JsValue::NULL, &path.into());
        let text = text.map_err(|thrown| io::Error::other(describe(&thrown)))?;
        if text.is_null() || text.is_undefined() {
            return Err(io::Error::other("there is no such file"));
        }
        text.as_string()
            .ok_or_else(|| io::Error::other("`include` did not return a string"))
    };
    let mut compiler = Compiler::new();
    if let Some(depth) = fields.max_include_depth {
        compiler = compiler.max_include_depth(depth);
    }
    let name = fields.name.as_deref().unwrap_or("rules.hark");
    let rules = compiler.compile_with(name, rules, load);
    rules.map(Rules).map_err(|rejected| rule_errors(&rejected))
}

/// Formats a rule file. Throws `RuleErrors` if it does not parse.
#[wasm_bindgen]
pub fn format(rules: &str) -> Result<String, JsValue> {
    hark::format("rules.hark", rules).map_err(|rejected| rule_errors(&rejected))
}

#[wasm_bindgen]
impl Rules {
    /// The names of the rules, in source order. Private rules are included.
    #[wasm_bindgen(getter)]
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        self.0.names().map(str::to_owned).collect()
    }

    /// The values that the rules declare as `external`.
    #[wasm_bindgen(getter)]
    pub fn externals(&self) -> Result<Externals, JsValue> {
        let externals = self.0.externals().map(|(name, ty)| ExternalFields {
            name,
            ty: ty.to_string(),
        });
        to_js(&externals.collect::<Vec<_>>())
    }

    /// Warnings about the rules.
    #[wasm_bindgen(getter)]
    pub fn warnings(&self) -> Result<Diagnostics, JsValue> {
        to_js(&diagnostics(self.0.warnings(), self.0.sources()))
    }

    /// Runs the rules over a HAR file. Throws if it is not one.
    ///
    /// It returns when it is done, so a large file SHOULD be scanned in a worker.
    #[expect(
        clippy::needless_pass_by_value,
        reason = "JavaScript gives the value away"
    )]
    pub fn scan(&self, har: HarSource, options: Option<ScanOptions>) -> Result<Report, JsValue> {
        let options = options.map_or(JsValue::UNDEFINED, Into::into);
        let fields: ScanFields = from_js(&options, "options")?;
        let limits = Limits::from(fields.limits);
        let mut scanner = self
            .0
            .scanner()
            .limits(limits)
            .redact_all(fields.redact_all.unwrap_or(false));
        for (name, json) in &fields.externals {
            let value = external_value(json)
                .ok_or_else(|| type_error(&format!("external value `{name}` cannot be used")))?;
            scanner
                .external(name, value)
                .map_err(|error| type_error(&error.to_string()))?;
        }
        let har = Har::load(&bytes(&har)?, limits).map_err(|e| Error::new(&e.to_string()))?;
        let report = scanner.scan(&har);
        let warnings = har.warnings().iter().map(|warning| WarningFields {
            entry: warning.entry,
            message: warning.message,
        });
        to_js(&ReportFields {
            matches: &report.matches,
            errors: report.errors.iter().map(rule_error).collect(),
            warnings: warnings.collect(),
        })
    }
}

fn from_js<T: Default + for<'de> Deserialize<'de>>(
    value: &JsValue,
    what: &str,
) -> Result<T, JsValue> {
    if value.is_null() || value.is_undefined() {
        return Ok(T::default());
    }
    let json = String::from(JSON::stringify(value)?);
    serde_json::from_str(&json).map_err(|error| type_error(&format!("{what}: {error}")))
}

fn to_js<T: JsCast>(value: &impl Serialize) -> Result<T, JsValue> {
    let json = serde_json::to_string(value).map_err(|error| Error::new(&error.to_string()))?;
    JSON::parse(&json).map(JsCast::unchecked_into)
}

fn bytes(har: &JsValue) -> Result<Vec<u8>, JsValue> {
    if let Some(text) = har.as_string() {
        return Ok(text.into_bytes());
    }
    if let Some(array) = har.dyn_ref::<Uint8Array>() {
        return Ok(array.to_vec());
    }
    if har.is_instance_of::<js_sys::ArrayBuffer>() {
        return Ok(Uint8Array::new(har).to_vec());
    }
    Err(type_error(
        "a HAR file must be a string, a Uint8Array or an ArrayBuffer",
    ))
}

fn external_value(json: &serde_json::Value) -> Option<Value> {
    if let Some(items) = json.as_array() {
        // A list cannot hold another.
        let scalars = items.iter().filter(|item| !item.is_array());
        let values: Vec<Value> = scalars.filter_map(external_value).collect();
        return (values.len() == items.len()).then(|| Value::list(values));
    }
    json.as_str()
        .map(Value::from)
        .or_else(|| json.as_bool().map(Value::from))
        .or_else(|| json.as_i64().map(Value::from))
        .or_else(|| json.as_f64().map(Value::from))
}

fn diagnostics<'a>(
    diagnostics: &'a [Diagnostic],
    sources: &'a SourceMap,
) -> Vec<DiagnosticFields<'a>> {
    let fields = diagnostics.iter().map(|diagnostic| {
        let span = diagnostic.span;
        let start = sources.locate(span);
        let end = sources.locate(Span::new(span.file, span.end, span.end));
        DiagnosticFields {
            severity: diagnostic.severity.to_string(),
            message: &diagnostic.message,
            help: diagnostic.help.as_deref(),
            file: start.file,
            line: start.line,
            column: start.column,
            end_line: end.line,
            end_column: end.column,
            text: diagnostic.render(sources),
        }
    });
    fields.collect()
}

fn rule_error(error: &RuleError) -> RuleErrorFields<'_> {
    RuleErrorFields {
        rule: &error.rule,
        scope: error.scope.to_string(),
        item: error.item,
        // The name that the limit has in `Limits`.
        limit: match error.limit {
            Limit::BodyBytes => "bodyBytes",
            Limit::Matches => "matches",
            Limit::Steps => "steps",
            Limit::LoopNesting => "loopNesting",
            Limit::JsonNesting => "jsonNesting",
        },
        message: error.to_string(),
    }
}

fn rule_errors(rejected: &Rejected) -> JsValue {
    let error = Error::new(&rejected.to_string());
    error.set_name("RuleErrors");
    let list = to_js::<JsValue>(&diagnostics(&rejected.diagnostics, &rejected.sources));
    match list.and_then(|list| Reflect::set(&error, &"diagnostics".into(), &list)) {
        Ok(_) => error.into(),
        Err(error) => error,
    }
}

fn type_error(message: &str) -> JsValue {
    js_sys::TypeError::new(message).into()
}

/// The message of something JavaScript threw, which can be anything.
fn describe(thrown: &JsValue) -> String {
    thrown
        .dyn_ref::<Error>()
        .map(|error| String::from(error.message()))
        .or_else(|| thrown.as_string())
        .unwrap_or_else(|| "`include` failed".to_owned())
}
