//! What an editor is told about a cursor, which the rules mark with `|`.

#![expect(
    clippy::unwrap_used,
    reason = "helpers of tests are not in `#[test]` functions"
)]

use std::io;

use hark_compiler::cursor::{Completions, Cursor, Description, ItemKind};
use hark_compiler::{Compiler, Extension, ExtensionFunction, Type};

const LIB: &str = "const FROM_LIB = [1, 2]\nprivate rule in_lib { condition: true }";

fn compiler() -> Compiler {
    Compiler::new().extension(Extension {
        name: "text".to_owned(),
        functions: vec![ExtensionFunction {
            name: "reversed".to_owned(),
            params: vec![Type::String],
            returns: Type::String,
        }],
    })
}

fn load(path: &str) -> io::Result<String> {
    match path {
        "lib.hark" => Ok(LIB.to_owned()),
        "broken.hark" => Ok("const GOOD = 1 const BAD = = const LAST = 2".to_owned()),
        _ => Err(io::ErrorKind::NotFound.into()),
    }
}

fn split(marked: &str) -> (String, usize) {
    (marked.replace('|', ""), marked.find('|').unwrap())
}

fn complete(marked: &str) -> Option<Completions> {
    let (text, offset) = split(marked);
    let cursor = Cursor {
        file: "a.hark",
        offset,
    };
    compiler().complete_with("a.hark", &text, cursor, load)
}

fn names(marked: &str) -> Vec<String> {
    let items = complete(marked).map(|found| found.items);
    let items = items.into_iter().flatten();
    items.map(|item| item.name).collect()
}

fn describe(marked: &str) -> Option<Description> {
    let (text, offset) = split(marked);
    let cursor = Cursor {
        file: "a.hark",
        offset,
    };
    compiler().describe_with("a.hark", &text, cursor, load)
}

fn detail(marked: &str) -> String {
    describe(marked).map_or("-".to_owned(), |found| found.item.detail)
}

/// A rule with this condition, which is not closed.
fn rule(condition: &str) -> String {
    format!("rule t {{ condition: {condition}")
}

#[track_caller]
fn assert_names(marked: &str, some: &[&str], none: &[&str]) {
    let names = names(marked);
    let has = |name: &&str| names.iter().any(|known| known == name);
    let missing: Vec<_> = some.iter().filter(|name| !has(name)).collect();
    let extra: Vec<_> = none.iter().filter(|name| has(name)).collect();
    assert!(missing.is_empty(), "{marked}: no {missing:?} in {names:?}");
    assert!(extra.is_empty(), "{marked}: {extra:?}");
}

#[test]
fn members_follow_the_type() {
    for (condition, some, none) in [
        (
            "request.|",
            vec!["method", "url", "body"],
            vec!["status", "and"],
        ),
        ("request.me| == \"GET\"", vec!["method"], vec![]),
        ("request.url.|", vec!["host", "path"], vec!["json"]),
        ("response.body.|", vec!["json", "form"], vec!["host"]),
        ("response.headers.|", vec!["has", "all"], vec!["name"]),
        ("response.headers[0].|", vec!["name", "value"], vec!["has"]),
        ("startedDateTime.|", vec!["hour"], vec![]),
        ("page.document.request.|", vec!["method"], vec![]),
        ("url(request.headers[\"origin\"]).|", vec!["host"], vec![]),
        ("jwt(request.url).|", vec!["payload"], vec![]),
        ("entry.|", vec!["request", "_initiator"], vec![]),
        ("response.|", vec!["_transferSize"], vec!["_initiator"]),
        ("in_domain(request.url.|", vec!["host"], vec![]),
        (
            "in_domain(\"a\", \"b\", request.url.|)",
            vec!["host"],
            vec![],
        ),
        ("nonsense(request.url.|)", vec!["host"], vec![]),
        ("tme > 1 and request.url.|", vec!["host"], vec![]),
        ("tme + request.url.|", vec!["host"], vec![]),
        ("$a in request.url.|", vec!["host"], vec![]),
    ] {
        assert_names(&rule(condition), &some, &none);
        assert_names(&format!("{} }}", rule(condition)), &some, &none);
        let next = "\nrule next { condition: true }";
        assert_names(&format!("{}{next}", rule(condition)), &some, &none);
    }
    for condition in ["request.method.|", "_initiator.|", "time.|", "nonsense.|"] {
        assert_eq!(complete(&rule(condition)), None, "{condition}");
    }
}

#[test]
fn variables_have_the_type_of_their_items() {
    for condition in [
        "for any x in response.cookies : ( x.|",
        "with x = response.cookies[0] : ( x.|",
        "with y = response.cookies, x = y[0] : ( x.|",
        "count([1 for x in response.cookies where x.|",
        "count([x.| for x in response.cookies]) > 1 }",
        "for any x in entries : ( for any x in response.cookies : ( x.|",
    ] {
        assert_names(&rule(condition), &["httpOnly", "domain"], &["request"]);
    }
    let names = names(&rule("for any c in response.cookies : ( |"));
    assert_eq!(names[0], "c");
    assert_names(
        &rule("(for any c in entries : ( true )) and |"),
        &[],
        &["c"],
    );
    let keyed = rule("for any k, v in response.headers : ( k| == v )");
    assert_eq!(detail(&keyed), "k: string");
}

#[test]
fn names_depend_on_the_scope() {
    let entry = ["request", "time", "_initiator", "entry", "page", "log"];
    assert_names(&rule("|"), &entry, &[]);
    assert_names(&rule("|"), &["count", "not", "for"], &["and", "matches"]);
    assert_names(&rule("|(true)"), &["count"], &["request"]);
    assert_names(&rule("| (true)"), &["count", "request"], &[]);

    let page = "rule t { scope: page condition: |";
    assert_names(
        page,
        &["page", "entries", "pages", "log"],
        &["request", "entry"],
    );
    let log = "rule t { scope: log condition: |";
    assert_names(log, &["entries", "pages", "log"], &["request", "page"]);

    let sets = "rule t { scope: log select: posts = request.method == \"POST\" other = ";
    assert_names(&format!("{sets}|"), &["request"], &["posts"]);
    assert_names(
        &format!("{sets}true condition: |"),
        &["posts", "other"],
        &["request"],
    );
    let sequence = format!("{sets}true condition: posts -> | }}");
    assert_names(&sequence, &["posts", "other"], &["count", "entries"]);
}

#[test]
fn names_come_from_what_is_above() {
    let above = r#"
        include "lib.hark"
        include "broken.hark"
        import "text"
        const LIMIT = 5
        const WORD = /\w+/
        external list OWN = ["a.example"]
        rule entry_rule { condition: true }
        rule log_rule { scope: log condition: true }
        "#;
    let below = "\nrule below { condition: true }";
    let known = [
        "FROM_LIB",
        "in_lib",
        "GOOD",
        "LAST",
        "text",
        "LIMIT",
        "OWN",
        "entry_rule",
    ];
    let text = format!("{above}rule t {{ condition: | }}{below}");
    assert_names(&text, &known, &["below", "log_rule", "t", "BAD"]);

    let text = format!("{above}rule t {{ scope: log condition: |");
    assert_names(&text, &["entry_rule", "log_rule"], &[]);
    let text = format!("{above}const T = |");
    assert_names(
        &text,
        &["LIMIT", "count"],
        &["OWN", "entry_rule", "text", "request"],
    );
    let text = format!("{above}rule t {{ condition: request.url matches |");
    assert_eq!(names(&text)[0], "WORD");
    assert_names(&text, &[], &["LIMIT", "count"]);
    let text = format!("{above}rule t {{ condition: text.|");
    assert_eq!(names(&text), ["reversed"]);
}

#[test]
fn a_definition_hides_what_hark_provides() {
    let text = "const time = 5 rule count { condition: true } rule t { condition: | }";
    let items = complete(text).unwrap().items;
    let kinds = |name| {
        let found = items.iter().filter(move |item| item.name == name);
        found.map(|item| item.kind).collect::<Vec<_>>()
    };
    assert_eq!(kinds("time"), [ItemKind::Constant]);
    assert_eq!(kinds("count"), [ItemKind::Rule]);
}

#[test]
fn patterns_are_named_with_their_sigil() {
    let patterns = "rule t { patterns: $one = \"a\" nocase $two = /b/ $ = \"c\" condition: ";
    for (condition, expected) in [
        ("$|", ["$one", "$two"]),
        ("$o|", ["$one", "$two"]),
        ("$one and $|", ["$one", "$two"]),
        ("#| > 1", ["#one", "#two"]),
        ("@|[1]", ["@one", "@two"]),
        ("any of ($|", ["$one", "$two"]),
    ] {
        assert_eq!(
            names(&format!("{patterns}{condition}")),
            expected,
            "{condition}"
        );
    }
    assert_eq!(names("rule t { patterns: $a = \"b\" $|"), [""; 0]);

    let target = "rule t { patterns: $a = \"b\" in ";
    assert_names(
        &format!("{target}|"),
        &["request", "entry"],
        &["count", "log", "time_"],
    );
    assert_names(&format!("{target}response.|"), &["body"], &[]);
    let looped = format!("{patterns}for any e in entries : ( $one in |");
    assert_names(&looped, &["e", "response"], &["count"]);
}

#[test]
fn the_word_at_the_cursor_is_replaced() {
    for (marked, word) in [
        ("rule t { condition: request.me|th", "meth"),
        ("rule t { condition: re|quest.method", "request"),
        ("rule t { condition: |", ""),
        ("rule t { patterns: $abc = \"\\u{e9}\" condition: $a|", "$a"),
    ] {
        let (text, _) = split(marked);
        assert_eq!(&text[complete(marked).unwrap().range], word, "{marked}");
    }
}

#[test]
fn nothing_is_suggested_inside_text() {
    for marked in [
        "rule t { condition: \"request.|\" }",
        "rule t { condition: request.url matches /a|/ }",
        "rule t { condition: true // request.|",
        "rule t { condition: time > 10| }",
        "rule |",
        "const |",
        "rule t { patterns: $a = \"b|",
    ] {
        assert_eq!(complete(marked), None, "{marked}");
    }
}

#[test]
fn words_are_described() {
    let text = r#"
        const STATIC = [
          "js",
          "css"
        ]
        external number LIMIT = 5
        global private rule done : a b {
          meta: description = "Finished"
          condition: true
        }
        rule t {
          patterns: $a = "x" nocase in request.url
          condition: CONDITION
        }"#;
    let with = |condition: &str| text.replace("CONDITION", condition);
    for (condition, expected) in [
        ("requ|est.url.host in STATIC", "request: request"),
        ("request.u|rl.host in STATIC", "url: url"),
        ("request.url.host| in STATIC", "host: string"),
        (
            "request.url.ext in STA|TIC",
            "const STATIC = [ \"js\", \"css\" ]",
        ),
        ("time > LIM|IT", "external number LIMIT = 5"),
        ("do|ne", "global private rule done : a b"),
        ("cou|nt(entries) > 1", "count(list)"),
        ("$|a", "$a = \"x\" nocase in request.url"),
        ("#a| > 1", "$a = \"x\" nocase in request.url"),
        ("not| done", "not"),
        ("request.method |matches /a/", "matches"),
        ("response.headers.h|as(\"a\")", "has(name) -> bool"),
        ("request.method == \"G|ET\"", "-"),
        ("tm|e > 1", "-"),
        ("request.|nope", "-"),
        ("time > 1 | and done", "-"),
        // Behind it, the rule is broken.
        ("request.meth|od == and", "method: string"),
    ] {
        assert_eq!(detail(&with(condition)), expected, "{condition}");
    }
    let rule = describe(&with("d|one")).unwrap();
    assert_eq!(rule.item.doc, "Finished");
    assert_eq!(&split(&with("d|one")).0[rule.range], "done");
}

#[test]
fn a_cursor_can_be_in_an_included_file() {
    let main = "const LIMIT = 5\ninclude \"part.hark\"";
    let part = "rule t { condition: response.status > ";
    let cursor = Cursor {
        file: "part.hark",
        offset: part.len(),
    };
    let completions = compiler()
        .complete_with("main.hark", main, cursor, |_| Ok(part.to_owned()))
        .unwrap();
    assert!(completions.items.iter().any(|item| item.name == "LIMIT"));
}

#[test]
fn every_offset_of_the_examples_has_an_answer() {
    let text = include_str!("../../../rules/examples.hark");
    let end = text.find("rule regular_beacon").unwrap();
    let text = &text[..end];
    let compiler = compiler();
    let (mut completed, mut described) = (0, 0);
    let from = text.find("rule token_leaves_after_login").unwrap();
    for offset in (from..=text.len()).step_by(3) {
        let cursor = Cursor {
            file: "a.hark",
            offset,
        };
        // Both the finished rules, and as far as someone who types them has got.
        let whole = compiler.complete_with("a.hark", text, cursor, load);
        // Only something that can be called fits there.
        let is_call = whole
            .as_ref()
            .is_some_and(|found| text[found.range.end..].starts_with('('));
        let Some(typed) = text.get(..offset) else {
            continue;
        };
        let typed = compiler.complete_with("a.hark", typed, cursor, load);
        let names = |found: Option<Completions>| {
            let items = found.into_iter().flat_map(|found| found.items);
            items.map(|item| item.name).collect::<Vec<_>>()
        };
        let (whole, typed) = (names(whole), names(typed));
        completed += usize::from(!typed.is_empty());
        assert!(
            is_call || whole.is_empty() || typed.iter().all(|name| whole.contains(name)),
            "{offset}: {typed:?} {whole:?}"
        );
        described += usize::from(
            compiler
                .describe_with("a.hark", text, cursor, load)
                .is_some(),
        );
    }
    assert!(completed > 100 && described > 50, "{completed} {described}");
}
