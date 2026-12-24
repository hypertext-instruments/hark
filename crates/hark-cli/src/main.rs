//! The `hark` command: scan HAR files, check rules and format them, also from an editor.

use std::fs;
use std::io::{self, BufWriter, ErrorKind, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anstream::{ColorChoice, eprintln};
use anyhow::{Context as _, anyhow, bail};
use clap::{Args, Parser, Subcommand, ValueEnum};
use hark::{Compiler, ExternalType, Har, Limits, Match, Rules, Severity, Value};

/// Match HARK rules against HAR files.
#[derive(Debug, Parser)]
#[command(name = "hark", version, about)]
struct Cli {
    #[command(subcommand)]
    command: Command,

    /// Whether to color errors, warnings and logs. Matches are never colored.
    #[arg(long, global = true, value_name = "WHEN", default_value = "auto")]
    color: Color,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum Color {
    /// In a terminal, unless `NO_COLOR` is set.
    Auto,

    /// Even in a file or pipe.
    Always,

    /// Not at all.
    Never,
}

impl From<Color> for ColorChoice {
    fn from(color: Color) -> Self {
        match color {
            Color::Auto => Self::Auto,
            Color::Always => Self::Always,
            Color::Never => Self::Never,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Scan HAR files and write one JSON object per match.
    Scan(Scan),

    /// Report errors and warnings in rule files.
    Check(Check),

    /// Format rule files in place.
    Fmt(Fmt),

    /// Run the language server, for an editor to talk to on standard input and output.
    Lsp(Lsp),
}

#[derive(Debug, Args)]
struct Scan {
    /// The rule file.
    rules: PathBuf,

    /// The HAR files, or `-` for standard input. With more than one, each match has a
    /// `file` field.
    #[arg(required = true)]
    hars: Vec<PathBuf>,

    /// Set an external value. A list is separated by commas, or a JSON array.
    #[arg(short, long = "define", value_name = "NAME=VALUE")]
    defines: Vec<String>,

    /// Report a hash instead of the matched text for every pattern.
    #[arg(long)]
    redact_all: bool,

    #[command(flatten)]
    limits: LimitArgs,

    #[command(flatten)]
    include: IncludeArgs,
}

#[derive(Debug, Args)]
struct Check {
    /// The rule files.
    #[arg(required = true)]
    rules: Vec<PathBuf>,

    #[command(flatten)]
    include: IncludeArgs,
}

#[derive(Debug, Args)]
struct Fmt {
    /// The rule files, or `-` to format standard input to standard output.
    #[arg(required = true)]
    rules: Vec<PathBuf>,

    /// Change nothing, and fail if a file is not formatted.
    #[arg(long)]
    check: bool,
}

#[derive(Debug, Args)]
struct Lsp {
    #[command(flatten)]
    include: IncludeArgs,
}

#[derive(Debug, Args)]
struct IncludeArgs {
    /// How deeply rule files may include each other.
    #[arg(long, value_name = "N", default_value_t = 16)]
    max_include_depth: usize,
}

#[derive(Debug, Args)]
#[command(next_help_heading = "Limits")]
struct LimitArgs {
    /// The largest decoded body a rule may read, in bytes.
    #[arg(long, value_name = "BYTES", default_value_t = Limits::default().body_bytes)]
    max_body: usize,

    /// The most matches of one pattern in one entry.
    #[arg(long, value_name = "N", default_value_t = Limits::default().matches)]
    max_matches: usize,

    /// The most steps for one rule on one entry, page or log.
    #[arg(long, value_name = "N", default_value_t = Limits::default().steps)]
    max_steps: u64,

    /// The deepest that loops may nest.
    #[arg(long, value_name = "N", default_value_t = Limits::default().loop_nesting)]
    max_loop_nesting: usize,

    /// The deepest that JSON may nest, at most 512.
    #[arg(long, value_name = "N", default_value_t = Limits::default().json_nesting)]
    max_json_nesting: usize,
}

impl LimitArgs {
    const fn limits(&self) -> Limits {
        Limits {
            body_bytes: self.max_body,
            matches: self.max_matches,
            steps: self.max_steps,
            loop_nesting: self.max_loop_nesting,
            json_nesting: self.max_json_nesting,
        }
    }
}

/// A match, and the file it is in if there are several.
#[derive(serde::Serialize)]
struct Line<'a> {
    #[serde(skip_serializing_if = "Option::is_none")]
    file: Option<String>,

    #[serde(flatten)]
    found: &'a Match,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    // Everything that writes to standard error follows this, the logger included.
    ColorChoice::from(cli.color).write_global();
    env_logger::init();
    log::debug!("{cli:?}");
    let result = match &cli.command {
        Command::Scan(args) => scan(args),
        Command::Check(args) => Ok(check(args)),
        Command::Fmt(args) => fmt(args),
        Command::Lsp(args) => lsp(args),
    };
    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::FAILURE,
        // Whoever was reading has seen enough, as in `hark scan ... | head`.
        Err(error) if is_broken_pipe(&error) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}: {error:#}", Severity::Error.colored());
            ExitCode::FAILURE
        }
    }
}

fn is_broken_pipe(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| {
        let io = cause.downcast_ref::<io::Error>().map(io::Error::kind);
        let json = cause
            .downcast_ref::<serde_json::Error>()
            .and_then(serde_json::Error::io_error_kind);
        io.or(json) == Some(ErrorKind::BrokenPipe)
    })
}

/// Compiles a rule file, and shows what is wrong with it. `None` means it has errors.
fn compile(path: &Path, compiler: &Compiler) -> Option<Rules> {
    match compiler.compile_file(path) {
        Ok(rules) => {
            for warning in rules.warnings() {
                eprintln!("{}\n", warning.render_colored(rules.sources()));
            }
            Some(rules)
        }
        Err(hark::Error::Rejected(rejected)) => {
            for diagnostic in &rejected.diagnostics {
                eprintln!("{}\n", diagnostic.render_colored(&rejected.sources));
            }
            None
        }
        Err(error) => {
            eprintln!("{}: {error}", Severity::Error.colored());
            None
        }
    }
}

/// Returns whether every file was scanned and every rule decided.
fn scan(args: &Scan) -> anyhow::Result<bool> {
    let limits = args.limits.limits();
    let compiler = Compiler::new()
        .max_include_depth(args.include.max_include_depth)
        .max_loop_nesting(limits.loop_nesting);
    let Some(rules) = compile(&args.rules, &compiler) else {
        return Ok(false);
    };
    let mut scanner = rules.scanner().limits(limits).redact_all(args.redact_all);
    for define in &args.defines {
        let (name, text) = define
            .split_once('=')
            .with_context(|| format!("`{define}` is not NAME=VALUE"))?;
        let ty = rules
            .externals()
            .find_map(|(external, ty)| (external == name).then_some(ty))
            .with_context(|| format!("the rules declare no external value `{name}`"))?;
        let value = external_value(ty, text).with_context(|| format!("bad value for `{name}`"))?;
        scanner.external(name, value)?;
    }

    let mut complete = true;
    let mut out = BufWriter::new(io::stdout().lock());
    for path in &args.hars {
        let har = match load(path, limits) {
            Ok(har) => har,
            Err(error) => {
                eprintln!(
                    "{}: {}: {error:#}",
                    Severity::Error.colored(),
                    path.display()
                );
                complete = false;
                continue;
            }
        };
        log::info!("{}: {} entries", path.display(), har.entry_count());
        for warning in har.warnings() {
            eprintln!(
                "{}: {}: {warning}",
                Severity::Warning.colored(),
                path.display()
            );
        }
        let report = scanner.scan(&har);
        for found in &report.matches {
            let file = (args.hars.len() > 1).then(|| path.display().to_string());
            serde_json::to_writer(&mut out, &Line { file, found })?;
            out.write_all(b"\n")?;
        }
        for error in &report.errors {
            eprintln!("{}: {}: {error}", Severity::Error.colored(), path.display());
            complete = false;
        }
        out.flush()?;
    }
    Ok(complete)
}

fn load(path: &Path, limits: Limits) -> anyhow::Result<Har> {
    let bytes = if path == Path::new("-") {
        let mut bytes = Vec::new();
        io::stdin().lock().read_to_end(&mut bytes)?;
        bytes
    } else {
        fs::read(path)?
    };
    Ok(Har::load(&bytes, limits)?)
}

/// Reads the text of an external value as its declared type.
fn external_value(ty: ExternalType, text: &str) -> anyhow::Result<Value> {
    Ok(match ty {
        ExternalType::String => Value::from(text),
        ExternalType::Number => match text.parse::<i64>() {
            Ok(value) => Value::from(value),
            Err(_) => match Value::from(text.parse::<f64>()?) {
                Value::Undefined => bail!("not a finite number"),
                value => value,
            },
        },
        ExternalType::Bool => Value::from(text.parse::<bool>()?),
        ExternalType::List if text.starts_with('[') => {
            let items: Vec<serde_json::Value> = serde_json::from_str(text)?;
            let items: Option<Vec<Value>> = items.iter().map(list_item).collect();
            let items = items
                .ok_or_else(|| anyhow!("a list can hold only strings, numbers and booleans"))?;
            Value::list(items)
        }
        ExternalType::List if text.is_empty() => Value::list(Vec::new()),
        ExternalType::List => Value::list(text.split(',').map(|s| s.trim().into()).collect()),
    })
}

fn list_item(json: &serde_json::Value) -> Option<Value> {
    json.as_str()
        .map(Value::from)
        .or_else(|| json.as_bool().map(Value::from))
        .or_else(|| json.as_i64().map(Value::from))
        .or_else(|| json.as_f64().map(Value::from))
}

/// Returns whether no file has errors.
fn check(args: &Check) -> bool {
    let compiler = Compiler::new().max_include_depth(args.include.max_include_depth);
    let mut valid = true;
    for path in &args.rules {
        valid &= compile(path, &compiler).is_some();
    }
    valid
}

/// Returns whether every file is, or now is, formatted.
fn fmt(args: &Fmt) -> anyhow::Result<bool> {
    let mut formatted = true;
    for path in &args.rules {
        let is_stdin = path == Path::new("-");
        let text = if is_stdin {
            io::read_to_string(io::stdin().lock())?
        } else {
            fs::read_to_string(path).with_context(|| path.display().to_string())?
        };
        let result = match hark::format(&path.display().to_string(), &text) {
            Ok(result) => result,
            Err(rejected) => {
                for diagnostic in &rejected.diagnostics {
                    eprintln!("{}\n", diagnostic.render_colored(&rejected.sources));
                }
                formatted = false;
                continue;
            }
        };
        if args.check {
            if result != text {
                eprintln!("{} is not formatted", path.display());
                formatted = false;
            }
        } else if is_stdin {
            io::stdout().lock().write_all(result.as_bytes())?;
        } else if result != text {
            fs::write(path, result).with_context(|| path.display().to_string())?;
        }
    }
    Ok(formatted)
}

fn lsp(args: &Lsp) -> anyhow::Result<bool> {
    let compiler = Compiler::new().max_include_depth(args.include.max_include_depth);
    hark_lsp::run(&compiler)?;
    Ok(true)
}
