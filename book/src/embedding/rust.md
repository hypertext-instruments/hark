# From Rust

The `hark` command is a small program around a library, and your program can use the same library.
Add it with:

```sh
cargo add hark-rules
```

It needs Rust 1.85 or newer. The package is `hark-rules` and the library in it is `hark`, because
the name `hark` belongs to an unrelated package. [docs.rs](https://docs.rs/hark-rules) describes
every type and function.

## A first program

This does what `hark scan rules.hark capture.har` does, without the JSON:

```rust,no_run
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

There are three steps, and each result can be used again:

1. **Compile** the rules once. `Compiler::compile_str` takes them as text instead of a file.
2. **Load** a recording. It is a slice of bytes, so it can come from anywhere.
3. **Scan** it. A scan cannot fail as a whole, but single rules can.

> **Always look at `report.errors`.** It lists the rules that
> [reached a limit](../problems/scans.md#a-rule-reached-a-limit). Whether they match is not known,
> so an empty `matches` alone does not mean that nothing was found.

## Reading a match

A match has the fields that [the output of the command](../cli/output.md) has:

```rust
# use hark::{Compiler, Har, Limits};
let rules = Compiler::new().compile_str(
    "rules.hark",
    r#"
    rule password_in_url : secret {
      patterns:
        $password = /password=\w+/ redact in request.url
      condition:
        $password
    }
    "#,
)?;
let har = br#"{"log": {"entries": [
    {"request": {"url": "https://shop.example/login?password=tulip"}}
]}}"#;
let har = Har::load(har, Limits::default())?;

let report = rules.scanner().scan(&har);
let found = &report.matches[0];
assert_eq!(found.rule, "password_in_url");
assert_eq!(found.tags, ["secret"]);
assert_eq!(found.entries, [0]);

let place = &found.matches[0];
assert_eq!((place.pattern.as_str(), place.target.as_str()), ("$password", "request.url"));
assert!(place.text.starts_with("sha256:"));
# Ok::<(), Box<dyn std::error::Error>>(())
```

`scope` says what matched, and `meta` has what the rule says about itself, in the order of the rule.
This prints the severe matches, and names the page if there is one:

```rust
use hark::{MetaValue, Scope};
# use hark::{Compiler, Har, Limits};
# let rules = Compiler::new().compile_str(
#     "rules.hark",
#     r#"
#     rule slow_page {
#       meta: severity = "high"
#       scope: page
#       condition: page.pageTimings.onLoad > 3s
#     }
#     rule any_entry { condition: true }
#     "#,
# )?;
# let har = br#"{"log": {
#     "pages": [{"id": "page_1", "pageTimings": {"onLoad": 3400}}],
#     "entries": [{}]
# }}"#;
# let har = Har::load(har, Limits::default())?;
# let report = rules.scanner().scan(&har);
# let mut severe = Vec::new();

for found in &report.matches {
    let is_severe = found.meta.0.iter().any(|(name, value)| {
        name == "severity" && *value == MetaValue::String("high".to_owned())
    });
    if !is_severe {
        continue;
    }
    match (found.scope, &found.page) {
        (Scope::Page, Some(page)) => println!("{} on page {page}", found.rule),
        _ => println!("{} on entries {:?}", found.rule, found.entries),
    }
#     severe.push((found.rule.as_str(), found.scope, found.page.as_deref()));
}
# assert_eq!(severe, [("slow_page", Scope::Page, Some("page_1"))]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

To write the same JSON as the command, use [serde_json](https://docs.rs/serde_json):

```rust
# use hark::{Compiler, Har, Limits};
# let rules = Compiler::new().compile_str("a.hark", "rule any_entry { condition: true }")?;
# let har = Har::load(br#"{"log": {"entries": [{}]}}"#, Limits::default())?;
# let report = rules.scanner().scan(&har);
for found in &report.matches {
    println!("{}", serde_json::to_string(found)?);
}
# assert_eq!(
#     serde_json::to_string(&report.matches[0])?,
#     r#"{"rule":"any_entry","scope":"entry","tags":[],"meta":{},"entries":[0],"matches":[]}"#,
# );
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Mistakes in the rules

If the rules have an error, compiling them fails. Print the error, and it looks as it does on the
command line. To show the problems in another way, such as in a form where people write rules, go
through them:

```rust
use hark::Compiler;

let result = Compiler::new().compile_str("rules.hark", "rule slow { condition: tim > 2s }");
let rejected = result.unwrap_err();
for problem in &rejected.diagnostics {
    let place = rejected.sources.locate(problem.span);
    println!("line {}, column {}: {}", place.line, place.column, problem.message);
    if let Some(help) = &problem.help {
        println!("{help}");
    }
#     assert_eq!((place.line, place.column), (1, 24));
#     assert_eq!(problem.message, "unknown name `tim`");
}
```

Warnings do not stop anything. They are in `rules.warnings()`, and those about a recording are in
`har.warnings()`.

## Settings and limits

The scanner takes what the options of the command set: the
[settings](../rules/files.md#settings) that rules declare as `external`, the limits, and whether to
hide all matched text:

```rust
use hark::{Limits, Value};
# use hark::{Compiler, Har};
# let rules = Compiler::new().compile_str(
#     "rules.hark",
#     "external list OWN_DOMAINS external number SLOW = 1s
#      rule r { condition: in_domain(request.url.host, OWN_DOMAINS) and time > SLOW }",
# )?;
# let har = br#"{"log": {"entries": [
#     {"time": 600, "request": {"url": "https://api.shop.example/"}}
# ]}}"#;
# let har = Har::load(har, Limits::default())?;

let limits = Limits {
    steps: 100_000_000,
    ..Limits::default()
};
let mut scanner = rules.scanner().limits(limits).redact_all(true);
scanner.external("OWN_DOMAINS", Value::list(vec!["shop.example".into()]))?;
scanner.external("SLOW", 500.0)?;

let report = scanner.scan(&har);
# assert_eq!(report.matches.len(), 1);
# assert!(scanner.external("NOPE", 1.0).is_err());
# Ok::<(), Box<dyn std::error::Error>>(())
```

`external` fails if no rule declares the name, or if the type is another. `rules.externals()` lists
what the rules declare.

## Many recordings

Compile once, and use one scanner for all. Rules, recordings and scanners can be shared between
threads:

```rust
# use hark::{Compiler, Har, Limits};
# let rules = Compiler::new().compile_str("a.hark", "rule any_entry { condition: true }")?;
# let har = Har::load(br#"{"log": {"entries": [{}]}}"#, Limits::default())?;
# let recordings = vec![har.clone(), har];
let scanner = rules.scanner();
std::thread::scope(|scope| {
    for har in &recordings {
        scope.spawn(|| {
            let report = scanner.scan(har);
            println!("{} matches", report.matches.len());
        });
    }
});
# Ok::<(), Box<dyn std::error::Error>>(())
```

The recordings may come from people you do not trust, and so may the rules: the
[limits](../cli/scan.md#limits) keep a single rule from running forever. They count for each rule
and each entry, so also set your own limits on the size of a recording and on the number of rules.

## Rules that are not in files

`compile_str` still looks for each `include` on the disk. To keep all rules in a database, or in
the program itself, give `compile_with` a function that finds the text for a path:

```rust
use std::collections::HashMap;
use std::io::ErrorKind;

use hark::Compiler;

let files = HashMap::from([(
    "common.hark",
    "private rule failed { condition: response.status >= 400 }",
)]);
let main = r#"
    include "common.hark"
    rule slow_failure { condition: failed and time > 2s }
"#;
let rules = Compiler::new().compile_with("main.hark", main, |path| {
    let text = files.get(path).ok_or(ErrorKind::NotFound)?;
    Ok((*text).to_owned())
})?;
# assert_eq!(rules.names().collect::<Vec<_>>(), ["failed", "slow_failure"]);
# Ok::<(), hark::Rejected>(())
```

If people whom you do not trust write the rules, always use `compile_with`. Otherwise an `include`
can point to any file that your program can read, and an error message can show a line of it.

## Your own functions

An extension gives rules functions that HARK does not have. Rules `import` it by its name:

```rust
use hark::{Compiler, Extension, Type};

let staff = ["ana", "ben"];
let company = Extension::new("company").function(
    "is_staff",
    [Type::String],
    Type::Bool,
    move |args| {
        let name = args[0].as_text();
        name.map(|name| staff.iter().any(|staff| staff.as_bytes() == name.as_ref())).into()
    },
);
let rules = Compiler::new().extension(company).compile_str(
    "rules.hark",
    r#"
    import "company"

    rule staff_login {
      condition:
        company.is_staff(request.queryString["user"])
    }
    "#,
)?;
# let har = br#"{"log": {"entries": [
#     {"request": {"queryString": [{"name": "user", "value": "ben"}]}},
#     {"request": {"queryString": [{"name": "user", "value": "eva"}]}},
#     {}
# ]}}"#;
# let har = hark::Har::load(har, hark::Limits::default())?;
# let report = rules.scanner().scan(&har);
# assert_eq!(report.matches.len(), 1);
# assert_eq!(report.matches[0].entries, [0]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

- The function gets as many values as it declares, and none of them is
  [missing](../rules/missing.md). If one is, HARK does not call the function, and the result is
  missing too.
- It can return `None` for “no result”, which becomes a missing value.
- It must not have side effects, since HARK does not promise how often it is called.
- It has to be fast. The limits do not count the time that it takes.

Rules that import an extension work only in your program. The `hark` command and the editors report
an error for them.
