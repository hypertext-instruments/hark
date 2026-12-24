# hark-rules

Matches HARK rules against HTTP Archive (HAR) files. HARK does for HAR files what
[YARA](https://virustotal.github.io/yara-x/) does for binaries: a rule names some patterns,
states a condition over them, and reports every place the condition holds.

```
cargo add hark-rules
```

The library is imported as `hark`. The package has another name because the `hark` crate is an
unrelated project.

```rust
use hark::{Compiler, Har, Limits};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rules = Compiler::new().compile_file("rules.hark")?;
    let har = Har::load(&std::fs::read("capture.har")?, Limits::default())?;
    let report = rules.scanner().scan(&har);
    for found in &report.matches {
        println!("{} matched entries {:?}", found.rule, found.entries);
    }
    for error in &report.errors {
        eprintln!("{error}");
    }
    Ok(())
}
```

`report.errors` lists the rules that reached a limit, so that whether they match is unknown.
Do not read an empty `matches` as "nothing found" without looking at it.

It also works as WebAssembly. Where there are no files to read, use `Compiler::compile_with`,
which asks your code for each `include`.

- [How to use the library](https://hypertext-instruments.github.io/hark/embedding/rust.html)
- [The language](https://github.com/hypertext-instruments/hark/blob/main/docs/spec.md)
- [Example rules](https://github.com/hypertext-instruments/hark/blob/main/rules/examples.hark)
- [hark-cli](https://crates.io/crates/hark-cli), the `hark` command
