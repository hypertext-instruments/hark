# Warnings

A warning marks something that is allowed, but probably not what you want. The rules can still be used.

## Pattern is not used

```hark,warning
rule key {
  patterns:
    $key = /AKIA[0-9A-Z]{16}/
    $example = "AKIAIOSFODNN7EXAMPLE"
  condition:
    $key
}
```

```text
rule.hark:4:5: warning: pattern `$example` is not used
  |
4 |     $example = "AKIAIOSFODNN7EXAMPLE"
  |     ^^^^^^^^
```

Use it in the condition, here as `$key and not $example`, or remove it.

## Pattern has no fixed bytes

```hark,warning
rule long_number {
  patterns:
    $number = /\d+/
  condition:
    $number in request.url
}
```

```text
rule.hark:3:5: warning: pattern `$number` has no fixed bytes to search for
  |
3 |     $number = /\d+/
  |     ^^^^^^^
  = help: it is tried at every position, and may match a great deal
```

HARK looks for the fixed part of a pattern first, which is what makes a search fast. A pattern like
this one has none. It is slower, and tends to match much more than you want. Add some text that has
to be next to it, such as `/card=\d+/`.

If the test is about one field, use an operator, as in `request.url.query matches /\d{16}/`.

## Only the first `set-cookie` header

```hark,warning
rule sets_session {
  condition:
    response.headers["set-cookie"] startswith "session="
}
```

```text
rule.hark:3:22: warning: this sees only the first `set-cookie` header
  |
3 |     response.headers["set-cookie"] startswith "session="
  |                      ^^^^^^^^^^^^
  = help: use `.all("set-cookie")`, or `response.cookies`
```

A response has one of these headers for each cookie, and `["set-cookie"]` gives only the first.
Go through `response.cookies`:

```hark
rule sets_session {
  condition:
    for any c in response.cookies : (c.name == "session")
}
```

## Always undefined

These say that a part of a rule can never have a value, so the rule can probably never match:

```hark,warning
rule from_office {
  condition:
    in_cidr(serverIPAddress, "10.0.0.0/40")
}
```

```text
rule.hark:3:30: warning: this is not a valid network, so the result is always undefined
  |
3 |     in_cidr(serverIPAddress, "10.0.0.0/40")
  |                              ^^^^^^^^^^^^^
```

The same is said of a time that is not a time, a JSONPath query that is not valid, and a group that
the regular expression in `extract` does not have.

## Loops nest too deep

```hark,warning
rule deep {
  condition:
    for any a in (1..2) : ( for any b in (1..2) : ( for any c in (1..2) : (
      for any d in (1..2) : ( for any e in (1..2) : ( a + b + c + d + e == 10 ) ) ) ) )
}
```

```text
rule.hark:1:6: warning: loops nest 5 deep, over the limit of 4, so this rule will report an error
  |
1 | rule deep {
  |      ^^^^
```

Each loop inside a loop multiplies the work, so there is a limit. This rule never matches. It reports
an error for every entry instead. If you do need it, scan with a higher `--max-loop-nesting`.
