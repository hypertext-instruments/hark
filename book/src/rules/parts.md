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

A name must be defined before it is used, so constants usually come first in the file.

## More than one rule

A file can have any number of rules, and each one is tested on its own. When they begin to repeat
each other, or the file gets long:

- [Rules that use other rules](reuse.md) explains how to write a test once and use it in many rules.
- [Rules in several files](files.md) explains `include`.
