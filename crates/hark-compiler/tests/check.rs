//! What the compiler accepts, and what it says about the rest.

use hark_compiler::{Compiled, Compiler, Extension, ExtensionFunction, Type};
use hark_syntax::Severity;

fn compiler() -> Compiler {
    Compiler::new().extension(Extension {
        name: "geo".to_owned(),
        functions: vec![ExtensionFunction {
            name: "country".to_owned(),
            params: vec![Type::String],
            returns: Type::String,
        }],
    })
}

fn compile(src: &str) -> Result<Compiled, Vec<String>> {
    compiler().compile_str("t.hark", src).map_err(|rejected| {
        let errors = rejected.diagnostics.iter();
        errors
            .filter(|diagnostic| diagnostic.severity == Severity::Error)
            .map(|diagnostic| {
                let place = rejected.sources.locate(diagnostic.span);
                format!("{}:{}: {}", place.line, place.column, diagnostic.message)
            })
            .collect()
    })
}

/// A rule in `scope` with a condition, after some declarations.
fn rule(scope: &str, condition: &str) -> String {
    format!(
        r#"import "geo"
        const CODES = [200, 404]
        const WORD = /\w+/
        const LIMIT = 2 * 5s
        external list OWN = ["shop.example"]
        external string TOKEN
        private rule posts {{ condition: request.method == "POST" }}
        private rule slow_page {{ scope: page condition: page.pageTimings.onLoad > 3s }}
        private rule busy {{ scope: log condition: count(entries) > 5 }}
        rule t {{
          scope: {scope}
          patterns: $a = "abc" $b1 = "def" $b2 = /gh/
          {}
          condition: any of them and {condition}
        }}"#,
        if scope == "entry" {
            ""
        } else {
            "select: s = posts"
        },
    )
}

#[track_caller]
fn accepts(scope: &str, conditions: &[&str]) {
    for condition in conditions {
        if let Err(errors) = compile(&rule(scope, condition)) {
            panic!("`{condition}` in {scope} scope: {errors:?}");
        }
    }
}

#[track_caller]
fn rejects(scope: &str, conditions: &[(&str, &str)]) {
    for (condition, want) in conditions {
        match compile(&rule(scope, condition)) {
            Ok(_) => panic!("`{condition}` in {scope} scope was accepted"),
            Err(errors) => assert!(
                errors.len() == 1 && errors[0].contains(want),
                "`{condition}` in {scope} scope: {errors:?}"
            ),
        }
    }
}

#[test]
fn the_example_rules_compile_without_warnings() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../../rules/examples.hark");
    let compiled = Compiler::new().compile_file(path.as_ref()).unwrap();
    assert_eq!(compiled.program.rules.len(), 17);
    assert_eq!(compiled.warnings, []);
}

/// The examples in the field reference, which are all entry-scope conditions.
#[test]
fn the_field_reference_type_checks() {
    accepts(
        "entry",
        &[
            "index < 50",
            r#"pageref == "p1""#,
            r#"page.title contains "shop""#,
            r#"startedDateTime >= datetime("2026-03-01T00:00:00Z")"#,
            "endedDateTime > startedDateTime",
            "time > 2s",
            r#"in_cidr(serverIPAddress, ["10.0.0.0/8", "203.0.113.0/24"])"#,
            r#"comment contains "retry""#,
            "isThirdParty == true",
            r#"request.url startswith "https://""#,
            r#"request.headers["authorization"] istartswith "bearer ""#,
            r#"for any p in request.postData.params : (p.fileName iendswith ".exe")"#,
            r#"request.body.json.user.role == "admin""#,
            r#"request.body.form["grant_type"] == "password""#,
            r#"request.queryString.all("id") == []"#,
            "response.status in (500..599)",
            r#"response.redirectURL.scheme == "http""#,
            r#"response.headers.has("content-security-policy")"#,
            r#"response.headers[0].name == "a""#,
            "count(response.headers) > 1",
            "response.body matches /<form/i",
            r#"response.body.json.items[0]["user-id"] == 1"#,
            "cache.beforeRequest.expires < startedDateTime",
            "timings.receive > 0.5 * time",
            r#"entry["_my-field"] == 1"#,
            r#"_initiator.type == "parser""#,
            "timings._blocked_queueing > 1s",
            "page.document.response.status == 200",
            r#"log.creator.name == "x""#,
            "startedDateTime.weekday in [6, 7]",
        ],
    );
}

#[test]
fn patterns_loops_and_functions_type_check() {
    accepts(
        "entry",
        &[
            "$a in request.headers[\"cookie\"] at 0",
            "$a in response.body at (0..1024)",
            "#a in request > 2 and @a[2] > !a",
            "2 of ($a, $b*) and 50% of ($*)",
            "for any of ($a, $b*) : (# in response.body > 5 and $ in request)",
            "for any m in _webSocketMessages : ($a in m.data)",
            "for any i in (0..2) : (request.url.segments[i] == \"admin\")",
            "for any key, value in response.body.json : (key icontains \"token\" and value == 1)",
            "for any name, value in request.headers : (name == value)",
            "for 3 h in response.headers : (h.name istartswith \"x-\")",
            "with t = jwt(request.headers[\"authorization\"]) : (t.header.alg == \"none\")",
            "extract(request.url, WORD, 0) == \"a\" and request.url matches WORD",
            "response.status in CODES and time < LIMIT and in_domain(request.url.host, OWN)",
            "(TOKEN ?? \"x\") == request.url",
            "geo.country(serverIPAddress) == \"SE\"",
            "posts and posts(entry)",
            "min([startedDateTime]) < startedDateTime",
            "distinct(request.headers)[0].name == \"a\"",
            "json(request.body).a.b == 1",
            "startedDateTime + 5s > startedDateTime",
        ],
    );
    accepts(
        "page",
        &[
            "slow_page and busy and posts(entries[0])",
            "count(s) > 0 and s -> s within 5s",
            "for any e in entries : ($a in e and $a in e.request.url.host)",
            "sum([e.response.content.size for e in entries where e.response.status == 200]) > 1MB",
        ],
    );
    accepts(
        "log",
        &[
            "for any p in pages : (slow_page(p))",
            "busy",
            "entries -> s",
        ],
    );
}

#[test]
fn unknown_names_are_errors() {
    rejects(
        "entry",
        &[
            ("reqest.method == \"a\"", "unknown name `reqest`"),
            ("request.metod == \"a\"", "unknown request field `metod`"),
            ("request.url.hots == \"a\"", "unknown part of a URL `hots`"),
            ("entry[\"nope\"] == 1", "unknown entry field `nope`"),
            ("lenn(request.url) > 1", "unknown function `lenn`"),
            ("$c", "unknown pattern `$c`"),
            ("any of ($c*)", "no pattern of this rule starts with `$c`"),
            (
                "geo.city(\"a\") == \"b\"",
                "unknown function of `geo` `city`",
            ),
            ("request.headers.get(\"a\")", "unknown list function `get`"),
        ],
    );
}

#[test]
fn mismatched_types_are_errors() {
    rejects(
        "entry",
        &[
            (
                "response.status == \"200\"",
                "cannot compare a number with a string",
            ),
            ("response.status", "must be a boolean"),
            ("not request.method", "must be a boolean"),
            (
                "startedDateTime > \"2026\"",
                "cannot compare a time with a string",
            ),
            ("isThirdParty < true", "cannot compare"),
            ("response.status contains \"2\"", "compares strings"),
            ("response.status in [\"200\"]", "cannot be in a list"),
            ("request.method in \"GET\"", "needs a list"),
            ("\"a\" in request.headers", "needs a list of values"),
            ("request.method in (1..2)", "cannot be in a list or range"),
            ("time + \"a\" > 1", "cannot add a string to a number"),
            (
                "startedDateTime + startedDateTime > startedDateTime",
                "cannot add",
            ),
            ("request.method * 2 > 1", "cannot multiply"),
            ("request.method matches \"a\"", "needs a regular expression"),
            ("/a/ == \"a\"", "regular expression can only follow"),
            ("WORD == \"a\"", "is a regular expression"),
            ("len(request.headers) > 1", "needs a string"),
            ("sum([\"a\"]) > 1", "needs a list of numbers"),
            ("count() > 1", "takes 1 argument, not 0"),
            ("request.headers.name == \"a\"", "has no field `name`"),
            (
                "request.headers[\"host\"].host == \"a\"",
                "a string has no field `host`",
            ),
            ("for any x in time : (true)", "needs a list or a range"),
            ("for any k, v in (1..2) : (true)", "a range has no keys"),
            ("$a in time", "cannot search a number"),
            ("$a in timings", "cannot search the timings object"),
            ("$ in request", "needs an enclosing"),
            (
                "geo.country(1) == \"SE\"",
                "expected a string, found a number",
            ),
        ],
    );
}

#[test]
fn scopes_limit_what_is_visible() {
    rejects(
        "entry",
        &[
            ("slow_page", "cannot refer to `slow_page`, a page rule"),
            ("busy", "cannot refer to `busy`, a log rule"),
        ],
    );
    rejects(
        "page",
        &[
            ("request.method == \"a\"", "no current entry"),
            ("$a in response.body", "no current entry"),
            ("_priority == \"High\"", "no current entry"),
            ("posts", "there is no current entry"),
            ("s", "must be a boolean, but this is a list of entries"),
            ("posts(page)", "expected the entry object"),
        ],
    );
    rejects(
        "log",
        &[
            ("page.title == \"a\"", "no current page"),
            ("slow_page", "there is no current page"),
            ("busy(1)", "takes no argument"),
        ],
    );
}

#[test]
fn files_and_rules_are_checked_as_a_whole() {
    for (src, want) in [
        (
            "rule a { condition: b } rule b { condition: true }",
            "unknown name `b`",
        ),
        (
            "rule a { condition: true } rule a { condition: true }",
            "already defined",
        ),
        (
            "rule a { select: s = true condition: true }",
            "`select` needs",
        ),
        (
            "rule a { scope: log select: s = true t = count(s) > 0 condition: count(t) > 0 }",
            "unknown name `s`",
        ),
        (
            "rule a { patterns: $x = \"a\" $x = \"b\" condition: $x }",
            "already defined",
        ),
        (
            "rule a { meta: x = 1 x = 2 condition: true }",
            "already defined",
        ),
        (
            "rule a { patterns: $x = \"a\" in time condition: $x }",
            "cannot search",
        ),
        (
            "rule a { patterns: $x = \"a\" in log.comment condition: $x }",
            "a part of an entry",
        ),
        ("import \"nope\"", "no extension"),
        ("include \"missing.hark\"", "cannot read"),
        (
            "external number N = \"a\"",
            "expected a number, found a string",
        ),
        ("external number N = 1 const M = N", "cannot depend on `N`"),
        ("const M = time", "cannot depend on `time`"),
        ("const R = /(/", "invalid regular expression"),
        ("rule private { condition: true }", "reserved word"),
    ] {
        let errors = compile(src)
            .err()
            .unwrap_or_else(|| panic!("accepted {src}"));
        assert!(
            errors.len() == 1 && errors[0].contains(want),
            "{src}: {errors:?}"
        );
    }
}

#[test]
fn one_mistake_is_one_error() {
    let src = "const A = nope rule r { patterns: $x = \"a\" nocase xor condition: $x and A == 1 }";
    assert_eq!(compile(src).unwrap_err().len(), 2);
    let src = "rule r { condition: nope or time == \"a\" or count(1) > 0 }";
    assert_eq!(compile(src).unwrap_err().len(), 3);
}

#[test]
fn warnings_do_not_reject() {
    for (condition, want) in [
        (
            "response.headers[\"Set-Cookie\"] == \"a\"",
            "only the first",
        ),
        (
            "in_cidr(serverIPAddress, \"10.0.0.0/33\")",
            "not a valid network",
        ),
        (
            "datetime(\"yesterday\") < startedDateTime",
            "not a valid ISO 8601 time",
        ),
        (
            "jsonpath(response.body, \"token\") == []",
            "not a valid JSONPath query",
        ),
        ("extract(request.url, /a/, 1) == \"a\"", "no group 1"),
        (
            "for any a in (1..1) : (for any b in (1..1) : (for any c in (1..1) : (
                for any d in (1..1) : (for any e in (1..1) : (true)))))",
            "loops nest 5 deep",
        ),
    ] {
        let compiled = compile(&rule("entry", condition)).unwrap();
        let messages: Vec<_> = compiled
            .warnings
            .iter()
            .map(|w| w.message.as_str())
            .collect();
        assert!(
            messages.len() == 1 && messages[0].contains(want),
            "{condition}: {messages:?}"
        );
    }
    let src = "rule r { patterns: $a = \"x\" $b = /\\w+/ condition: $b }";
    let warnings = compile(src).unwrap().warnings;
    assert!(warnings[0].message.contains("`$a` is not used"));
    assert!(warnings[1].message.contains("no fixed bytes"));
}

#[test]
fn long_chains_of_rules_are_rejected() {
    let chain = |length: usize| {
        let mut src = "rule r0 { condition: true }".to_owned();
        for n in 1..=length {
            src.push_str(&format!(" rule r{n} {{ condition: r{} }}", n - 1));
        }
        src
    };
    assert!(compile(&chain(32)).is_ok());
    assert!(compile(&chain(33)).unwrap_err()[0].contains("more than 32 deep"));
}
