# The parts of a rule

This rule uses every part that a rule about one request can have:

```hark
rule card_number_sent : exfil privacy {
  meta:
    description = "A form field with a card number goes to another company"
    severity = "high"
  patterns:
    $field = /card_?number=\d+/i redact in request.body
  condition:
    $field and isThirdParty
}
```

| Part | What it is for |
| --- | --- |
| `rule card_number_sent` | The name. It must be unique. |
| `: exfil privacy` | Tags, to group rules |
| `meta:` | Facts about the rule: text, numbers, `true` or `false` |
| `patterns:` | What to search for. See [Patterns](patterns.md). |
| `condition:` | When the rule matches. See [Conditions](conditions.md). |

Only the name and the condition are required, and the parts must be in this order. Rules about a
page or the whole file can also have `scope:` and `select:`, which come before and after
`patterns:`. See [Pages and whole files](scopes.md).

Text after `//` is a comment, and so is text between `/*` and `*/`.

## Constants

Give a value a name if you use it more than once:

```hark
const STATIC = ["js", "css", "png", "svg", "woff2"]
const SLOW = 500ms

rule slow_static_file : performance {
  condition:
    request.url.ext in STATIC and time > SLOW
}
```

A value that the person who scans should be able to change is an
[external value](../cli/scan.md#setting-values).

## Rules that use other rules

A rule can use the name of a rule above it, which is true if that rule matches the same entry.
Mark a rule as `private` if it only helps others and should not be reported:

```hark
private rule is_login {
  condition:
    request.method == "POST" and request.url.path endswith "/login"
}

rule login_without_https {
  condition:
    is_login and request.url.scheme == "http"
}
```

A `global` rule is a gate. Where it does not match, no other rule about entries runs. This
one leaves out requests that never got an answer:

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

## Several files

`include` inserts another file, found relative to the one that includes it:

```text
include "common.hark"
```

All files share one set of names, so two rules cannot have the same name even if they are in
different files. Including a file twice does no harm.
