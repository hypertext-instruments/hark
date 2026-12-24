//! Runs compiled HARK rules against HAR files.
//!
//! # Examples
//!
//! ```
//! use hark_compiler::Compiler;
//! use hark_engine::Scanner;
//! use hark_har::{Har, LoadOptions};
//!
//! let rules = "rule server_error { condition: response.status in (500..599) }";
//! let program = Compiler::new().compile_str("a.hark", rules).unwrap().program;
//! let har = br#"{"log": {"entries": [{"response": {"status": 503}}]}}"#;
//! let har = Har::from_slice(har, LoadOptions::default()).unwrap();
//!
//! let report = Scanner::new(&program).unwrap().scan(&har);
//! assert_eq!(report.matches[0].rule, "server_error");
//! ```

mod eval;
mod evidence;
mod functions;
mod limits;
mod report;
mod scan;
mod search;
mod sequence;
mod value;

pub use limits::{Limit, Limits};
pub use report::{Match, Meta, PatternMatch, Report, RuleError};
pub use scan::{Error, HostFunction, HostFunctions, Scanner};
pub use value::{Body, Object, Value};
