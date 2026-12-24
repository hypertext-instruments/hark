# Patterns

A pattern is something to search for. Name it with a `$` under `patterns:`, and use the name in
the condition.

```hark
rule patterns_of_each_kind {
  patterns:
    $text = "BEGIN PRIVATE KEY"
    $regex = /api[_-]?key\s*[:=]\s*\w{20,}/i
    $bytes = { 50 4B 03 04 }
  condition:
    any of them
}
```

- **Text** in quotes is matched exactly.
- **A regular expression** stands between slashes. After the second, `i` ignores case, `s` lets
  `.` match a line break, and `m` lets `^` and `$` match at every line. There are no lookarounds
  and no backreferences, which keeps every search fast.
- **Bytes** are hexadecimal. `??` is any byte, `[4]` skips four of them, `[2-6]` two to six, and
  `(01 | 02)` is either one.

Is a pattern better than `contains` or `matches`? A pattern can search many places at once, appears
in the report, and knows about encodings. For a test of a single field, an operator is shorter.

## Where to search

By default, text and regular expressions search the whole entry, and bytes search both bodies. Add
`in` to search less, which is faster and avoids surprises:

```hark,patterns
$a = "password=" in request.body
$b = /AKIA[0-9A-Z]{16}/ in request.url, request.headers, request.body
$c = "sid=" in request.headers["cookie"]
```

Useful places are `request`, `response`, `request.url`, `request.headers`, `request.body`,
`response.headers` and `response.body`. Any other text field works too. See
[Search targets](../specification.md#search-targets).

## Modifiers

Words after a pattern change how it matches:

| Modifier | Effect |
| --- | --- |
| `nocase` | Ignores case |
| `fullword` | Does not match inside a longer word |
| `base64`, `base64url` | Finds the text inside Base64 data |
| `urlenc` | Finds the text even if parts of it are written as `%XX` |
| `hexenc` | Finds the text written as hex digits |
| `wide` | Finds the text as UTF-16 |
| `xor` | Finds the text XORed with any one byte |
| `redact` | Reports a hash in place of the text |
| `private` | Leaves the pattern out of the report |

```hark,patterns
$a = "password" nocase fullword
$b = "cardnumber" base64 in request.body
$c = "../../etc/passwd" urlenc in request.url
$d = /bearer [\w.-]+/i redact in request.headers
```

`base64` and `hexenc` find only the encoded form. To find the plain one too, write two patterns.
The specification says [which modifiers go together](../specification.md#modifiers).

## In the condition

| Expression | True if |
| --- | --- |
| `$a` | It was found |
| `not $a` | It was not found |
| `$a in response.body` | It was found there, whatever its own `in` says |
| `$a at 0` | It was found at the very start |
| `#a > 3` | It was found more than three times |
| `any of them` | At least one pattern was found |
| `all of them` | Every pattern was found |
| `2 of ($a, $b*)` | At least two were, of `$a` and those whose names begin with `$b` |

`@a` is the position of the first match and `!a` is its length.

This rule finds programs that pretend to be images. `at 0` makes sure that the bytes are at the
start of the file, and not somewhere in a picture:

```hark
rule program_as_image : malware {
  patterns:
    $windows = { 4D 5A }
    $linux = { 7F 45 4C 46 }
  condition:
    response.mime startswith "image/" and
    ($windows in response.body at 0 or $linux in response.body at 0)
}
```
