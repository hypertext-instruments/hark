//! Turns HARK rule files into a checked [`Program`](program::Program).
//!
//! Every name is resolved and every type checked here, so that what is left to go wrong
//! during a scan is the data and the limits.

pub mod builtins;
pub mod cursor;
pub mod pattern;
pub mod program;
mod resolve;
mod suggest;
mod typeck;
pub mod types;

pub use resolve::{Compiled, Compiler, Error, Rejected};
pub use types::{Extension, ExtensionFunction, Type};
