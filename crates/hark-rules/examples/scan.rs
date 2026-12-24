//! Scans a HAR file and lists the rules that matched.
//!
//! ```text
//! cargo run -p hark-rules --example scan -- rules/examples.hark capture.har
//! ```

use hark::{Compiler, Har, Limits};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let (Some(rules), Some(har)) = (args.next(), args.next()) else {
        return Err("usage: scan RULES HAR".into());
    };
    let rules = Compiler::new().compile_file(rules)?;
    let har = Har::load(&std::fs::read(har)?, Limits::default())?;
    let report = rules.scanner().scan(&har);
    for found in &report.matches {
        println!("{} matched entries {:?}", found.rule, found.entries);
    }
    for error in &report.errors {
        eprintln!("{error}");
    }
    Ok(())
}
