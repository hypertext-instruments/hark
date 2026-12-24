//! Errors and warnings that point at source text.

use std::fmt;

use crate::span::{SourceMap, Span};

/// How serious a [`Diagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    /// The rule file is rejected.
    Error,

    /// The rule file is usable, but something looks wrong.
    Warning,
}

impl Severity {
    /// The name with ANSI colors: red for an error, and yellow for a warning.
    #[must_use]
    pub fn colored(self) -> String {
        format!("{}{self}{RESET}", self.color())
    }

    const fn color(self) -> &'static str {
        match self {
            Self::Error => "\x1b[1;31m",
            Self::Warning => "\x1b[1;33m",
        }
    }
}

impl fmt::Display for Severity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Error => "error",
            Self::Warning => "warning",
        })
    }
}

/// One problem found in a rule file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diagnostic {
    /// How serious the problem is.
    pub severity: Severity,

    /// Where the problem is.
    pub span: Span,

    /// What the problem is.
    pub message: String,

    /// How to fix it, when there is a likely fix.
    pub help: Option<String>,
}

impl Diagnostic {
    /// Creates an error.
    #[must_use]
    pub fn error(span: Span, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Error,
            span,
            message: message.into(),
            help: None,
        }
    }

    /// Creates a warning.
    #[must_use]
    pub fn warning(span: Span, message: impl Into<String>) -> Self {
        Self {
            severity: Severity::Warning,
            ..Self::error(span, message)
        }
    }

    /// Attaches a suggested fix.
    #[must_use]
    pub fn with_help(mut self, help: impl Into<String>) -> Self {
        self.help = Some(help.into());
        self
    }

    /// Formats the problem with its file, line, column and the source line it is on.
    ///
    /// Control characters in the source are replaced, so that showing a rule file's
    /// mistakes cannot send commands to a terminal.
    #[must_use]
    pub fn render(&self, sources: &SourceMap) -> String {
        self.render_with(sources, |_, text| text.to_owned())
    }

    /// Like [`render`](Self::render), with ANSI colors for a terminal.
    #[must_use]
    pub fn render_colored(&self, sources: &SourceMap) -> String {
        self.render_with(sources, |style, text| format!("{style}{text}{RESET}"))
    }

    fn render_with(&self, sources: &SourceMap, paint: impl Fn(&str, &str) -> String) -> String {
        let place = sources.locate(self.span);
        let line = sources.line(self.span);
        let gutter = " ".repeat(place.line.to_string().len());
        // Tabs are kept so the marker lines up however wide a terminal shows them.
        let pad: String = line
            .chars()
            .take(place.column - 1)
            .map(|c| if c == '\t' { '\t' } else { ' ' })
            .collect();
        let rest = line.chars().count().saturating_sub(place.column - 1);
        let width = sources
            .text(self.span.file)
            .get(self.span.start..self.span.end)
            .map_or(1, |text| text.chars().count())
            .clamp(1, rest.max(1));
        let color = self.severity.color();
        let bar = paint(DIM, "|");
        let mut out = format!(
            "{}: {}: {}\n{gutter} {bar}\n{} {bar} {}\n{gutter} {bar} {pad}{}",
            printable(&place.to_string()),
            paint(color, &self.severity.to_string()),
            paint(BOLD, &printable(&self.message)),
            paint(DIM, &place.line.to_string()),
            printable(line),
            paint(color, &"^".repeat(width)),
        );
        if let Some(help) = &self.help {
            let label = paint(CYAN, "help");
            out.push_str(&format!("\n{gutter} = {label}: {}", printable(help)));
        }
        out
    }
}

const RESET: &str = "\x1b[0m";
const BOLD: &str = "\x1b[1m";
const DIM: &str = "\x1b[2m";
const CYAN: &str = "\x1b[1;36m";

/// Replaces each control character but tab with U+FFFD, which keeps columns the same.
fn printable(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_control() && c != '\t' {
                char::REPLACEMENT_CHARACTER
            } else {
                c
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_are_optional_and_the_source_cannot_add_any() {
        let mut sources = SourceMap::new();
        let text = "ab \x1b[2Jcd\u{9b}";
        let file = sources.add("a.hark", text);
        let span = Span {
            file,
            start: 0,
            end: 2,
        };
        let problem = Diagnostic::error(span, "bad \x1b]0;x\x07").with_help("fix it");
        let plain = problem.render(&sources);
        assert_eq!(
            plain,
            "a.hark:1:1: error: bad \u{fffd}]0;x\u{fffd}\n  |\n1 | ab \u{fffd}[2Jcd\u{fffd}\n  | ^^\n  = help: fix it"
        );
        let mut colored = problem.render_colored(&sources);
        assert!(colored.contains("\x1b[1;31merror\x1b[0m"));
        for style in [RESET, BOLD, DIM, CYAN, Severity::Error.color()] {
            colored = colored.replace(style, "");
        }
        assert_eq!(colored, plain);
    }
}
