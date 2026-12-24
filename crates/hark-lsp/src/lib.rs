//! A [language server](https://microsoft.github.io/language-server-protocol/) for HARK
//! rules, which `hark lsp` runs. It reports what `hark check` does, on the text in the
//! editor rather than the files on disk, and formats like `hark fmt`.
//!
//! This crate is a part of `hark-cli` and can change at any time.

mod server;
mod text;
mod uri;

use std::io;

use hark::Compiler;
use lsp_server::Connection;

/// Why the server stopped before the editor asked it to.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Standard input or output failed.
    #[error(transparent)]
    Io(#[from] io::Error),

    /// The editor sent something that is not allowed at that point.
    #[error("the editor broke the protocol: {0}")]
    Protocol(String),
}

/// Serves an editor on standard input and output until it disconnects.
///
/// Nothing else MAY write to standard output meanwhile.
///
/// # Errors
///
/// Returns an error if the connection fails, or ends without the editor saying so.
pub fn run(compiler: &Compiler) -> Result<(), Error> {
    let (connection, threads) = Connection::stdio();
    let result = server::serve(&connection, compiler);
    // The threads end once nothing can be sent to them.
    drop(connection);
    threads.join()?;
    result
}
