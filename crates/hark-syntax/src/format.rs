//! Formats rule files.
//!
//! The formatter works on tokens. It keeps comments and line breaks where the author put
//! them, and decides indentation, the spaces between tokens, and blank lines.

use crate::diagnostic::Diagnostic;
use crate::lexer::{Token, TokenKind, is_reserved, tokenize_with_comments};
use crate::parser::parse;
use crate::span::FileId;

const SECTIONS: &[&str] = &["condition", "meta", "patterns", "scope", "select"];

/// Formats a rule file.
///
/// Formatting its own output changes nothing.
///
/// # Errors
///
/// Returns the syntax errors of a file that does not parse, which is left alone.
///
/// # Examples
///
/// ```
/// use hark_syntax::{format::format, span::FileId};
///
/// let src = "rule a{\ncondition:\ntime>2s\n}";
/// let want = "rule a {\n  condition:\n    time > 2s\n}\n";
/// assert_eq!(format(FileId(0), src).unwrap(), want);
/// ```
pub fn format(file: FileId, src: &str) -> Result<String, Vec<Diagnostic>> {
    parse(file, src)?;
    let tokens = tokenize_with_comments(file, src).map_err(|error| vec![error])?;
    let mut formatter = Formatter {
        src,
        tokens: &tokens,
        out: String::with_capacity(src.len()),
        open: Vec::new(),
        line: 0,
        in_rule: false,
    };
    formatter.run();
    Ok(formatter.out)
}

struct Formatter<'a> {
    src: &'a str,
    tokens: &'a [Token],
    out: String,

    /// For each open bracket, the output line it is on.
    open: Vec<usize>,

    line: usize,
    in_rule: bool,
}

impl<'a> Formatter<'a> {
    fn text(&self, at: usize) -> &'a str {
        let span = self.tokens[at].span;
        &self.src[span.start..span.end]
    }

    fn kind(&self, at: usize) -> TokenKind {
        self.tokens[at].kind
    }

    fn run(&mut self) {
        let mut previous_end = 0;
        for at in 0..self.tokens.len() {
            if self.kind(at) == TokenKind::Eof {
                break;
            }
            let gap = &self.src[previous_end..self.tokens[at].span.start];
            let breaks = gap.matches('\n').count();
            if at > 0 && breaks > 0 {
                self.out.push('\n');
                self.line += 1;
                let after_open = self.kind(at - 1) == TokenKind::LBrace;
                if breaks > 1 && !after_open && self.kind(at) != TokenKind::RBrace {
                    self.out.push('\n');
                    self.line += 1;
                }
                let indent = self.indent(at);
                self.out.push_str(&" ".repeat(indent));
            } else if at > 0 && self.space_before(at) {
                self.out.push(' ');
            }
            self.track(at);
            self.out.push_str(self.text(at).trim_end());
            previous_end = self.tokens[at].span.end;
        }
        if !self.out.is_empty() {
            self.out.push('\n');
        }
    }

    /// Updates the bracket and rule state for the token about to be written.
    fn track(&mut self, at: usize) {
        match self.kind(at) {
            TokenKind::LParen | TokenKind::LBracket => self.open.push(self.line),
            TokenKind::RParen | TokenKind::RBracket => {
                self.open.pop();
            }
            TokenKind::LBrace => self.in_rule = true,
            TokenKind::RBrace => self.in_rule = false,
            _ => {}
        }
    }

    fn indent(&self, at: usize) -> usize {
        // A comment is indented like the code after it.
        let code = (at..self.tokens.len())
            .find(|&at| self.kind(at) != TokenKind::Comment)
            .unwrap_or(at);
        let base = if !self.in_rule || self.kind(code) == TokenKind::RBrace {
            0
        } else if self.is_section(code) {
            2
        } else {
            4
        };
        // Brackets that close at the start of this line belong to the line that opened them.
        let is_closing =
            |at: usize| matches!(self.kind(at), TokenKind::RParen | TokenKind::RBracket);
        let closing = (at..self.tokens.len())
            .take_while(|&next| is_closing(next) && (next == at || !self.starts_line(next)))
            .count();
        // Brackets opened on the same line indent once between them.
        let mut lines = self.open[..self.open.len().saturating_sub(closing)].to_vec();
        lines.dedup();
        base + 2 * lines.len()
    }

    /// Whether the source has a line break before the token.
    fn starts_line(&self, at: usize) -> bool {
        let gap = self.tokens[at - 1].span.end..self.tokens[at].span.start;
        self.src[gap].contains('\n')
    }

    /// Whether the token starts a section header.
    fn is_section(&self, at: usize) -> bool {
        self.in_rule
            && self.open.is_empty()
            && self.kind(at) == TokenKind::Name
            && SECTIONS.contains(&self.text(at))
            && self.kind(at + 1) == TokenKind::Colon
    }

    /// Whether the token is a name, as opposed to a reserved word used as one.
    fn is_plain_name(&self, at: usize) -> bool {
        self.kind(at) == TokenKind::Name
            && (!is_reserved(self.text(at))
                || matches!(self.text(at), "entry" | "page" | "log")
                || (at > 0 && self.kind(at - 1) == TokenKind::Dot))
    }

    /// Whether the token ends an operand, so that a `-` after it subtracts.
    fn ends_operand(&self, at: usize) -> bool {
        self.is_plain_name(at)
            || matches!(
                self.kind(at),
                TokenKind::Number
                    | TokenKind::Str
                    | TokenKind::CountId
                    | TokenKind::OffsetId
                    | TokenKind::LengthId
                    | TokenKind::RParen
                    | TokenKind::RBracket
            )
    }

    /// Whether the token is inside the parentheses of an `xor(..)` modifier.
    fn in_xor_range(&self, at: usize) -> bool {
        at >= 3 && self.kind(at - 2) == TokenKind::LParen && self.text(at - 3) == "xor"
    }

    fn space_before(&self, at: usize) -> bool {
        let previous = self.kind(at - 1);
        match self.kind(at) {
            TokenKind::Comment => return true,
            TokenKind::RParen
            | TokenKind::RBracket
            | TokenKind::Comma
            | TokenKind::Dot
            | TokenKind::DotDot
            | TokenKind::Percent => return false,
            TokenKind::Colon => return !self.is_section(at - 1),
            TokenKind::LParen if self.is_plain_name(at - 1) || self.text(at - 1) == "xor" => {
                return false;
            }
            TokenKind::LBracket
                if self.is_plain_name(at - 1)
                    || matches!(
                        previous,
                        TokenKind::OffsetId
                            | TokenKind::LengthId
                            | TokenKind::RParen
                            | TokenKind::RBracket
                    ) =>
            {
                return false;
            }
            TokenKind::Minus if self.in_xor_range(at) => return false,
            _ => {}
        }
        match previous {
            TokenKind::LParen | TokenKind::LBracket | TokenKind::Dot | TokenKind::DotDot => false,
            TokenKind::Minus => at >= 2 && self.ends_operand(at - 2) && !self.in_xor_range(at - 1),
            _ => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn formatted(src: &str) -> String {
        format(FileId(0), src).unwrap()
    }

    #[test]
    fn spaces_and_indentation_are_normalized() {
        let src = r#"
const A=[ "a","b" ]


// about r
private   rule r:x y{
 meta:
  n=-1
 patterns:
 $a="k" xor( 0x01 - 0x1f )in request.headers [ "cookie" ] // trailing
   $b = { 4D ?? }
 condition:

 for any c in response.cookies:(
 c.name=="a"and   not( -1<#a )and 50 % of( $* )
 )and with x=[
 @a [ 1 ]- 2..3
 ]:(true)
}"#;
        // `2..3` in a list does not parse, so use a range where one is allowed.
        let src = src.replace("- 2..3", "- 2");
        let want = r#"const A = ["a", "b"]

// about r
private rule r : x y {
  meta:
    n = -1
  patterns:
    $a = "k" xor(0x01-0x1f) in request.headers["cookie"] // trailing
    $b = { 4D ?? }
  condition:

    for any c in response.cookies : (
      c.name == "a" and not (-1 < #a) and 50% of ($*)
    ) and with x = [
      @a[1] - 2
    ] : (true)
}
"#;
        assert_eq!(formatted(&src), want);
        assert_eq!(formatted(want), want);
    }

    #[test]
    fn brackets_opened_together_indent_once() {
        let src =
            "rule r {\n  condition:\n    count(distinct([\n      1,\n      2\n    ])) > 1\n}\n";
        assert_eq!(formatted(src), src);
    }

    #[test]
    fn nested_blocks_close_at_the_level_they_opened() {
        let src = "rule r {
  condition:
    for any a in x : (
      for any b in y : (
        a == b
      )
    )
}
";
        assert_eq!(formatted(src), src);
    }

    #[test]
    fn a_file_that_does_not_parse_is_an_error() {
        assert!(format(FileId(0), "rule {").is_err());
    }
}
