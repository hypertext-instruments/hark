# Rules that use other rules

The same test is often part of several rules. Write it once, as a rule of its own, and use its name
in the others:

```hark
private rule is_login {
  condition:
    request.method == "POST" and request.url.path endswith "/login"
}

rule login_without_https : auth {
  condition:
    is_login and request.url.scheme == "http"
}

rule slow_login : performance {
  condition:
    is_login and time > 2s
}
```

`is_login` is true if that rule matches the same entry. The rule that you use must come first in
the file.

## Private rules

A `private` rule is not reported. Use it for rules that only help others, such as `is_login`. The
name of a rule without `private` works in the same way, and that rule is also reported on its own.

A report never shows what the patterns of another rule found. If you want to see the text that
matched, put the pattern in the rule that is reported.

## Always true or false

A test can be [undefined](missing.md), but a rule either matches or does not. So `not` works on the
name of a rule, even where a value is missing:

```hark
private rule is_nginx {
  condition:
    response.headers["server"] icontains "nginx"
}

rule another_server {
  condition:
    not is_nginx
}
```

`another_server` also matches a response without a `server` header. With the test written out, as
`not (response.headers["server"] icontains "nginx")`, it would not.

## Rules about entries, pages and the file

In a rule about a page or the whole file, there is no current entry, so say which one you mean:

```hark
private rule is_error {
  condition:
    response.status >= 500
}

rule many_errors {
  scope: log
  condition:
    count([e for e in entries where is_error(e)]) >= 3
}

rule errors_then_success {
  scope: log
  select:
    failed = is_error
    worked = response.status == 200
  condition:
    failed -> failed -> worked within 10s
}
```

In `select:`, the name alone is enough, since each line there is a test of one entry.

| Used in | A rule about an entry | A rule about a page | A rule about the file |
| --- | --- | --- | --- |
| A rule about an entry, or `select:` | `name` | Not possible | Not possible |
| A rule about a page | `name(e)` | `name` | `name` |
| A rule about the file | `name(e)` | `name(p)` | `name` |

`e` stands for an entry and `p` for a page, such as the variable of a loop over `log.pages`.

## Rules that decide for all others

A `global` rule is a gate. Where it does not match, no other rule about entries runs. This one
leaves out requests that never got an answer:

```hark
global private rule has_answer {
  condition:
    response.status > 0
}

rule not_found {
  condition:
    response.status == 404
}
```

- It does not matter where in the file the `global` rule is.
- If there are several, an entry has to pass all of them.
- Without `private`, it is also reported, for every entry that it lets through.
- It only affects rules with the same `scope:`. A rule about the file still finds every entry in
  `entries`.

Use it with care. A gate is easy to forget, and the rules behind it are silent about everything
that it keeps out.

## Values

A rule holds a test. For a value, such as a list of domains, use a [constant](parts.md#constants).
A constant can also be a regular expression, to use with `matches`:

```hark
const SESSION_NAME = /sess|auth|token/i

rule session_cookie_from_others {
  condition:
    isThirdParty and
    for any c in response.cookies : (c.name matches SESSION_NAME)
}
```

Patterns are the exception: they belong to one rule, and cannot use a constant.

To share rules and constants between files, see [the next page](files.md).
