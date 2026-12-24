//! Source text to syntax tree for the HARK rule language.
//!
//! This crate knows the grammar and nothing about HAR files, so a formatter or a language
//! server can use it alone.
//!
//! # Examples
//!
//! ```
//! use hark_syntax::{parse, span::SourceMap};
//!
//! let mut sources = SourceMap::new();
//! let file = sources.add("a.hark", "rule slow { condition: time > 2s }");
//! let ast = parse(file, sources.text(file)).unwrap();
//! assert_eq!(ast.items.len(), 1);
//! ```

pub mod ast;
pub mod cursor;
pub mod diagnostic;
pub mod format;
pub mod lexer;
mod literal;
mod parser;
pub mod span;
pub mod words;

pub use diagnostic::{Diagnostic, Severity};
pub use parser::{MAX_NESTING, Partial, parse, parse_partly};
