# Errors

If a rule file has an error, HARK does not scan with it. It shows where the error is, and often how
to fix it:

```hark,error
rule not_found {
  condition:
    response.status == "404"
}
```

```text
rule.hark:3:5: error: `==` cannot compare a number with a string
  |
3 |     response.status == "404"
  |     ^^^^^^^^^^^^^^^^^^^^^^^^
```

The first line has the file, the line and the column. The `^` marks point at the part that is
wrong. A line that starts with `help` suggests what to do.

HARK reports every error that it finds, so you can fix them all at once. This page lists the
common ones.

## Cannot compare

As above, the two sides are of different kinds, so the comparison could never be true. A status is
a number, so write it without quotes: `response.status == 404`.

A time and a text are different kinds too:

```hark,error
rule recent {
  condition:
    startedDateTime > "2026-01-01"
}
```

```text
rule.hark:3:5: error: `>` cannot compare a time with a string
  |
3 |     startedDateTime > "2026-01-01"
  |     ^^^^^^^^^^^^^^^^^^^^^^^^^^^^^^
  = help: turn the string into a time with `datetime(...)`
```

## Unknown name

```hark,error
rule html {
  condition:
    response.mimetype == "text/html"
}
```

```text
rule.hark:3:14: error: unknown response field `mimetype`
  |
3 |     response.mimetype == "text/html"
  |              ^^^^^^^^
```

Names are case-sensitive. The specification lists [the fields](../specification.md#response), and
an editor with `hark lsp` completes them.

The same happens to a rule that is used above the place where it is defined. Move it up.

## The condition must be a boolean

```hark,error
rule has_trackers {
  scope: page
  select:
    tracker = isThirdParty
  condition:
    tracker
}
```

```text
rule.hark:6:5: error: the condition must be a boolean, but this is a list of entries
  |
6 |     tracker
  |     ^^^^^^^
  = help: test whether a list has items with `count(...) > 0`
```

HARK never treats a number, a text or a list as true or false. Say what you want to know about it,
such as `count(tracker) > 0`, or `defined response.body`.

## No current entry

```hark,error
rule slow_page {
  scope: page
  condition:
    time > 2s
}
```

```text
rule.hark:4:5: error: there is no current entry for `time` in `page` scope
  |
4 |     time > 2s
  |     ^^^^
  = help: loop over `entries`, or name a set in `select`
```

A rule about a page or the whole file sees many entries, so it has to say which one it means. See
[Pages and whole files](../rules/scopes.md).

## `select` in a rule about one entry

```hark,error
rule logins {
  select:
    login = request.url.path == "/login"
  condition:
    count(login) > 3
}
```

```text
rule.hark:3:5: error: `select` needs `scope: page` or `scope: log`
  |
3 |     login = request.url.path == "/login"
  |     ^^^^^
  = help: an entry rule sees one entry at a time, so it has no sets
```

Add `scope: page` or `scope: log`, before `select:`.

## Expected something else

The text is not valid HARK. The error is at the marked place, or just before it:

```hark,error
rule server_error {
  condition:
    response.status = 500
}
```

```text
rule.hark:3:21: error: expected an operator or `}`, found `=`
  |
3 |     response.status = 500
  |                     ^
  = help: compare with `==`
```

Common causes:

- `=` in a condition. Comparing is `==`.
- `/` to divide. Division is `\`.
- `and` or `or` left over at the end of the condition.
- A missing `)` or `}`.
- `&&`, `||` and `!`. HARK has `and`, `or` and `not`.

## Comparisons cannot be chained

```hark,error
rule client_error {
  condition:
    400 <= response.status < 500
}
```

```text
rule.hark:3:28: error: comparisons cannot be chained
  |
3 |     400 <= response.status < 500
  |                            ^
  = help: join two comparisons with `and`
```

A range is shorter: `response.status in (400..499)`.

## Invalid regular expression

```hark,error
rule key_without_test {
  patterns:
    $key = /key-(?!test)\w+/
  condition:
    $key
}
```

```text
rule.hark:3:12: error: invalid regular expression: look-around, including look-ahead and look-behind, is not supported
  |
3 |     $key = /key-(?!test)\w+/
  |            ^^^^^^^^^^^^^^^^^
```

HARK leaves out lookarounds and backreferences, because they can make a search take forever. Use two
patterns: one for what you want, and one for what you do not.

A `{` that is not a repetition such as `{3,5}` has to be written `\{`.

## Modifiers that do not go together

```hark,error
rule encoded {
  patterns:
    $a = "password" nocase base64
  condition:
    $a
}
```

```text
rule.hark:3:28: error: `base64` cannot be combined with `nocase`
  |
3 |     $a = "password" nocase base64
  |                            ^^^^^^
```

The specification says [which ones do](../specification.md#modifiers). Often two patterns and
`any of them` say the same.

## Already defined

```hark,error
const LIMIT = 5
external number LIMIT = 10

rule slow {
  condition:
    time > LIMIT
}
```

```text
rule.hark:2:17: error: `LIMIT` is already defined
  |
2 | external number LIMIT = 10
  |                 ^^^^^
```

Rules, constants and external values share one set of names, across all included files.
