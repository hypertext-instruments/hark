# HARK: a rule language for matching HAR files

Dec 23, 2026 · Hypertext Instruments

HARK is a declarative rule language that does for HTTP Archive (HAR) files what [YARA](https://virustotal.github.io/yara-x/) does for binaries. A rule names some patterns, states a condition over them, and reports every place the condition holds. The unit of matching is one HAR entry: a request, its response, and the cache, timing and connection data recorded with them.

This is draft 0.1. Rule files use the extension `.hark` and are UTF-8.

```hark
rule bearer_token_in_url : secret {
  meta:
    severity = "high"
  patterns:
    $jwt = /eyJ[\w-]+\.eyJ[\w-]+\.[\w-]*/ redact in request.url
  condition:
    $jwt and isThirdParty
}
```

The rule fires on any entry whose URL carries a JSON Web Token to a site other than the one that served the page. The `redact` modifier keeps the token itself out of the report.

### What changes from YARA

YARA here means YARA-X, the version under active development. The original YARA is in maintenance mode.

| Topic | YARA-X | HARK |
| --- | --- | --- |
| Unit scanned | A file or process memory | An entry, a page, or the whole log |
| Where patterns search | One flat buffer | Named parts: URL, headers, bodies, WebSocket messages |
| Structured fields | Through modules such as `pe` | Built in, using the HAR field names |
| Relating several items | Not available | `select` sets, `->` sequences, loops over entries |
| Missing data | `undefined` | `undefined`, plus HAR’s `-1` and `null`, plus the `??` default operator |
| Encodings | `base64`, `base64wide`, `wide`, `xor` | `base64`, `wide`, `xor`, plus `base64url`, `urlenc` and `hexenc` |
| Secrets in reports | Printed as matched | Hidden with `redact` |
| A loop over missing data | `false`, so `not for any …` over it is true | `undefined`, so `not for any …` over it is too |
| A match within a range of offsets | `$a in (0..100)` | `$a at (0..100)`, because `in` names a place such as `response.body` |
| Dividing integers | Gives an integer | Gives a double |
| Section name | `strings` | `patterns` |
| Removed |  | Bitwise operators, `%` as modulo, `uint8()` and similar, `filesize`, `of` with boolean expressions |

### Design goals

- **Familiar.** A YARA author can read a HARK rule without a manual. `$a`, `#a`, `@a`, `!a`, `them`, and `any of` keep their meanings.
- **Uses HAR’s names.** Any field in the file can be written as it appears there: `response.content.mimeType`.
- **Predictable cost.** No recursion, no unbounded loops, and regular expressions that run in linear time.
- **Quiet on bad data.** Incomplete captures are normal, so a missing field makes a test fail rather than stopping the scan.

HARK does not modify HAR files, replay traffic, or make network requests.

## Execution model

Each rule has one scope, which decides how many times its condition runs and which names it can see. The default is `entry`.

| Scope | Condition runs | Names available | Use it for |
| --- | --- | --- | --- |
| `entry` | Once per entry | All entry fields unqualified, plus `entry`, `page`, `log`, `entries`, `pages` | Secrets, headers, cookies, status codes, slow requests |
| `page` | Once per item in `log.pages` | `page`, `log`, `pages`, and `entries` limited to that page | Page weight, load time, third-party counts |
| `log` | Once per file | `log`, `pages`, `entries` | Sequences, beaconing, values that move between requests |

In `page` and `log` scope there is no current entry, so a bare `request` is a compile error. Reach entries through a loop variable (`e.request.url`) or a `select` set.

An implementation evaluates a file in this order:

1. Parse the HAR as UTF-8 JSON, ignoring a byte-order mark. Where a JSON object has the same key twice, here or in a body, the last one counts. If `log.entries` is missing or not an array, report a file error and stop.
2. Number the entries from 0 in file order. This number is `index`, and every report uses it.
3. Decode bodies as described under Bodies and decoding.
4. Run `entry` rules on every entry, then `page` rules on every page, then `log` rules.
5. On each entry or page, run rules in the order they are written, `global` rules first.

Matches are reported in the same order: those on entry 0, then on entry 1 and so on, then those on each page, then those on the log.

File order and time order can differ. `entries` is in file order, while `->` always uses `startedDateTime`, with `index` breaking ties.

### Global and private rules

- A `private` rule is evaluated and can be referenced, but is never reported.
- A `global` rule is a gate for its own scope. If a `global` entry rule is false for an entry, no other entry rule is evaluated on that entry. Page and log rules still see the entry.
- If the result of a `global` rule is an error, no other rule of its scope is evaluated on that item. The error is reported even if the rule is `private`.

### Referring to other rules

A rule may refer only to rules defined above it, which rules out cycles.

Write the name alone to test the current item, as in `to_other_company and request.method == "POST"`. To test a particular entry or page, call the rule: `to_other_company(e)`.

| Written in | To an `entry` rule | To a `page` rule | To a `log` rule |
| --- | --- | --- | --- |
| An `entry` rule or a `select` predicate | `name` or `name(e)` | Compile error | Compile error |
| A `page` rule | `name(e)` | `name` or `name(p)` | `name` |
| A `log` rule | `name(e)` | `name(p)` | `name` |

A reference is `true` if the rule matches and `false` if it does not, never `undefined`. A rule that a `global` rule kept from being evaluated on an entry does not match it. If the result of the rule is an error, so is the result of the rule that refers to it.

## Rule structure

A rule has up to five sections, always in this order. Only `condition` is required.

```hark
private rule name : tag1 tag2 {
  meta:                       // facts about the rule, copied to the report
    description = "text"
    revision = 3
    reviewed = true
  scope: log                  // entry (default), page or log
  patterns:                   // text, regex and byte patterns
    $p = "needle" nocase in response.body
  select:                     // named sets of entries (page and log scope only)
    posts = request.method == "POST"
  condition:                  // one boolean expression
    $p and count(posts) > 3
}
```

### Sections

| Section | Contents | Rules |
| --- | --- | --- |
| `meta` | `name = value` pairs | Values are strings, numbers or booleans. They have no effect on matching. |
| `scope` | `entry`, `page` or `log` | See Execution model. |
| `patterns` | Pattern definitions | IDs are unique in the rule. `$` alone is an anonymous pattern, reachable only through `them` or `$*`. An unused pattern is a warning. |
| `select` | `name = predicate` pairs | The predicate is an entry-scope expression, run on each entry in scope. Compile error in `entry` scope. |
| `condition` | One expression | Must be boolean. |

### File-level declarations

These may appear anywhere outside a rule, before first use.

| Declaration | Meaning |
| --- | --- |
| `include "common.hark"` | Inserts another rule file, resolved relative to this one. Including a file twice has no further effect. |
| `import "name"` | Loads a host-provided extension, whose functions are called as `name.function()`. Compile error if the host does not provide it. |
| `const STATIC = ["js", "css"]` | A named constant: a value, or a regular expression. It can use functions and the constants above it, but not the HAR file, rules or external values. |
| `external list OWN_DOMAINS = ["shop.example"]` | A value the host supplies at run time, with an optional default, written like a constant. Types are `string`, `number`, `bool` and `list`. With no default and no supplied value it is `undefined`. |

Rules, constants, external values and extensions share one set of names, across included files too. Defining a name twice is a compile error.

### Which definition a name refers to

Names inside a rule may hide others. The first of these that defines the name is used:

1. a variable of a loop, comprehension or `with`, innermost first;
2. a set in `select`;
3. a rule, constant or external value;
4. a field or other name that HARK provides.

A field added to HARK later therefore never changes what an existing rule means. A hidden entry field can still be reached through its entry, as `entry.time`. In a call such as `count(x)`, `count` is a rule if there is one with that name, and otherwise a function.

### Lexical rules

- **Comments:** `// to end of line` and `/* block */`. Blocks do not nest.
- **Names:** a letter or underscore, then letters, digits or underscores. Names are case-sensitive.
- **Strings:** double-quoted, on one line. Escapes are `\"`, `\\`, `\n`, `\r`, `\t`, `\xNN` and `\u{N}`.
- **Regular expressions:** `/.../` followed by any of the flags `i`, `s` and `m`, described under Patterns. Write a slash as `\/`.
- **Numbers:** decimal, or hexadecimal as `0x1F`. A suffix sets the unit: `ms`, `s`, `m`, `h` and `d` convert to milliseconds, while `KB` and `MB` multiply by 1,024 and 1,048,576.
- **Reserved words** are the quoted words in the grammar, `true` and `false`. They cannot be used as the name of anything a rule file defines. After a dot they are ordinary names, so `queryString.all("id")` is valid. `entry`, `page` and `log` are reserved, and also name the current entry, its page and the log.

Time literals are plain numbers in milliseconds, the unit HAR uses, so `time > 2s` and `time > 2000` are the same test.

## Types and operators

### Types

| Type | Examples | Notes |
| --- | --- | --- |
| bool | `true`, `isThirdParty` | A number or string is never treated as a boolean. |
| number | `404`, `1.5`, `2s`, `100KB` | 64-bit integers and doubles. Division always gives a double, as does an integer result that does not fit. |
| string | `"POST"`, `request.method` | A sequence of bytes, normally UTF-8. |
| url | `request.url`, `response.redirectURL` | Works as a string, and also has parts such as `.host`. |
| time | `startedDateTime` | Subtracting two times gives milliseconds. Parts are `.epoch` (ms), `.hour`, `.weekday` (1 = Monday) and `.date` (a string such as `"2026-03-01"`), in the timestamp’s own offset. |
| body | `request.body`, `response.body` | Works as a string, and also has `.json` and `.form`. |
| named list | `request.headers`, `response.cookies` | A list of name and value items that can be looked up by name. |
| list | `[1, 2]`, `entries` | Ordered. Index from 0, or from the end with negative numbers. |
| dynamic | `_initiator`, `response.body.json` | Type is known only at run time. |
| undefined | A missing field | See below. |

Comparing two known, incompatible types, such as `response.status == "200"`, is a compile error. If a dynamic value turns out to have the wrong type, the result is `undefined`.

### Undefined values

A value is `undefined` when:

- the field is absent or `null`;
- a size or timing field holds `-1`, HAR’s marker for “not available”;
- `serverIPAddress` is an empty string;
- an index, name lookup or conversion finds nothing;
- a number is divided by zero, or is too large for a double.

It then behaves as follows:

| Expression | Result |
| --- | --- |
| `undefined or X`, `X or undefined` | `X` |
| `undefined and X` | `false` |
| `not undefined` | `undefined` |
| `undefined == X`, `undefined != X`, `undefined < X` | `undefined` |
| `defined undefined` | `false` |
| `undefined ?? X` | `X` |
| A whole condition that is `undefined` | No match |

An item of a list that cannot be compared with `x` does not make `x in list` undefined. It is not equal to `x`, and the other items still count.

Because `-1` becomes `undefined`, `timings.dns < 5` does not fire on a connection that did no DNS lookup. A rule cannot tell `-1` from an absent field: which of the two a file has depends mostly on the tool that wrote it, so a rule that relied on the difference would not work on other captures.

The `not` row causes the most mistakes. HAR marks a cookie’s `secure` and `httpOnly` flags as optional, so `not c.secure` is `undefined` when the flag is missing, and the rule stays silent. Write `not (c.secure ?? false)` instead.

### Operators

From tightest to loosest binding:

| Level | Operators | Notes |
| --- | --- | --- |
| 1 | `.` `[ ]` `( )` | Field, index or name lookup, call |
| 2 | `-` (unary) |  |
| 3 | `??` | Left side if defined, otherwise the right side |
| 4 | `*` `\` | Division is `\`, as in YARA, because `/` starts a regular expression |
| 5 | `+` `-` | `+` also joins two strings |
| 6 | `==` `!=` `<` `<=` `>` `>=` `in` `matches`, and the string operators | Do not chain: `a < b < c` is a syntax error |
| 7 | `not` `defined` |  |
| 8 | `and` | Stops at the first false operand |
| 9 | `or` | Stops at the first true operand |

`==` and `!=` compare values of any one type. Two lists are equal if they have equal items in the same order, and two JSON objects if they have equal members in any order. Inside JSON, `null` equals `null`, and values of different types are not equal. `<`, `<=`, `>` and `>=` compare numbers, times or strings. Strings are ordered by their bytes, so `"Z" < "a"` is true.

### String and membership operators

| Operator | Ignores case with | True when |
| --- | --- | --- |
| `==` | `iequals` | The strings are identical |
| `contains` | `icontains` | The right side occurs in the left |
| `startswith` | `istartswith` | The left side begins with the right |
| `endswith` | `iendswith` | The left side ends with the right |
| `matches` | the `i` flag | The regular expression matches anywhere. Anchor with `^` and `$`. |
| `in` |  | The value is in a list, `x in [1, 2]`, or an inclusive range, `x in (200..299)` |

Case folding covers ASCII letters only. To test a domain, use `in_domain()` rather than `endswith`, because `"evilshop.example" endswith "shop.example"` is true.

## Patterns

A pattern is something to search for, optional modifiers, and an optional list of places to search.

```hark
patterns:
  $text  = "password" nocase fullword
  $regex = /api[_-]?key\s*[:=]\s*\w{20,}/i in request.body, response.body
  $bytes = { 4D 5A [58] ?? ?? 00 00 } in response.body
  $multi = "cardnumber" base64 in request
```

### Three kinds

- **Text** matches its exact UTF-8 bytes.
- **Regular expressions** use RE2-style syntax over bytes. There are no backreferences and no lookaround, so matching time is linear in the input. A non-ASCII literal stands for its UTF-8 bytes. Repetitions are `{3}`, `{3,}`, `{,5}` and `{3,5}`. Any other `{` must be written `\{`, as in YARA-X, so that a slip such as `[0-9]{1:5}` is an error rather than a pattern that never matches.
  - `.` is any byte except a newline, and `\w`, `\d`, `\s` and `\b` know only ASCII.
  - The flag `i` ignores ASCII case. `s` lets `.` match a newline too. `m` lets `^` and `$` match at the start and end of each line, instead of only at the start and end of the text.
- **Byte patterns** use YARA-X’s hex syntax: `??` for any byte, `4?` for any low nibble, `~00` for any byte except this one, `[4]` or `[2-6]` for a jump, and `(01 | 02)` for alternatives. Jumps must have an upper limit.

Matches of one pattern in one buffer do not overlap. The search resumes after the end of the previous match. A match is never empty: where a regular expression matches no bytes, there is no match.

### Modifiers

| Modifier | Applies to | Effect | Cannot combine with |
| --- | --- | --- | --- |
| `nocase` | text, regex | Ignores ASCII case | `xor`, `base64`, `base64url`, `urlenc`, `hexenc` |
| `fullword` | text, regex | No ASCII letter or digit directly before or after. With `xor`, the bytes before and after are decoded first. | `base64`, `base64url` |
| `wide` | text | Matches the text as UTF-16LE | `base64`, `base64url`, `urlenc`, `hexenc`, `xor` |
| `ascii` | text | With `wide`, also matches the plain form |  |
| `xor`, `xor(0x01-0x1f)` | text | Matches the text XORed with one byte from the range, by default 0x00 to 0xff | every other encoding |
| `base64` | text | Matches the text inside Base64 data, at all three alignments | every other encoding |
| `base64url` | text | The same, with the URL-safe alphabet | every other encoding except `base64` |
| `urlenc` | text | Lets any byte appear either literally or as `%XX` | every other encoding |
| `hexenc` | text | Matches the text written as hex digits, in either case | every other encoding |
| `redact` | all | Reports a hash instead of the matched text |  |
| `private` | all | Leaves the match out of the report |  |

`base64`, `base64url`, `hexenc` and `wide` replace the plain form. To find both, define two patterns. Base64 forms need at least three bytes of text.

### Search targets

Any path can be a target. What it searches depends on its type:

| Target | Buffers searched |
| --- | --- |
| `entry` | Everything in `request`, `response` and `_webSocketMessages` |
| `request` | The URL, each header, and the body |
| `response` | The status text, each header, and the body |
| `request.url`, `request.url.path`, … | That string |
| `request.headers` | Each header, as `Name: value` |
| `request.headers["cookie"]` | The value of every header with that name, each on its own |
| `request.cookies`, `request.queryString`, `request.postData.params` | Each item, as `name=value` |
| `request.body`, `response.body` | The decoded body |
| `_webSocketMessages` | The `data` of each message, decoded from Base64 if the message is binary |
| Any other string field | That string |

If a pattern has no `in` clause, text and regex patterns search `entry`, and byte patterns search both bodies. `entry` leaves out `cookies` and `queryString`, because the `Cookie` header and the URL already contain those bytes.

The URL is searched as recorded. For percent-encoded text, use `urlenc` or target `request.url.decoded`.

A target that is `undefined` has no buffers, so a pattern is not found in it: `$a in response.body` is `false` when there is no body, and `not $a in response.body` is `true`.

### Using patterns in a condition

| Expression | Meaning |
| --- | --- |
| `$a` | At least one match |
| `$a in response.body` | At least one match there. This overrides the pattern’s own `in` clause. |
| `$a at 0` | A match at that offset in its buffer |
| `$a in response.body at (0..1024)` | A match that starts within that range |
| `#a`, `#a in request` | Number of matches |
| `@a`, `@a[2]` | Offset of the first or second match, counting from 1 |
| `!a`, `!a[2]` | Length of that match |
| `2 of ($a, $b*)` | At least two of these patterns match |
| `any of them in request.headers` | At least one pattern matches in the headers |
| `50% of ($*)` | At least half of all patterns match |

Matches are ordered by target as listed in the pattern, then by position. In `page` and `log` scope a bare `$a` searches every entry in scope. Use `$a in e.response.body` to search one.

## Entry field reference

Every field of a HAR 1.2 entry is available under its own name. Fields marked **derived** are computed by HARK and do not exist in the file. Names and types follow the [HAR format draft](https://webperfwg.org/specs/HAR/Overview.html).

In `entry` scope these paths are written as shown. In a loop, put the variable first: `e.request.method`.

### Entry

| Field | Type | Example |
| --- | --- | --- |
| `index` | number, derived | `index < 50` |
| `pageref` | string | `pageref == "p1"` |
| `page` (the page `pageref` names) | page, derived | `page.title contains "shop"` |
| `startedDateTime` | time | `startedDateTime >= datetime("2026-03-01T00:00:00Z")` |
| `endedDateTime` (start plus `time`) | time, derived | `endedDateTime > startedDateTime` |
| `time` (total elapsed, ms) | number | `time > 2s` |
| `serverIPAddress` | string | `in_cidr(serverIPAddress, ["10.0.0.0/8", "203.0.113.0/24"])` |
| `connection` | string | `connection == "1"` |
| `comment` (also on every sub-object) | string | `comment contains "retry"` |
| `isThirdParty` | bool, derived | `isThirdParty == true` |

`isThirdParty` is true when the entry’s `request.url.site` differs from that of the page’s document. The document, also available as `page.document`, is the entry with the earliest `startedDateTime` on the page, ties going to the lower `index`, whose response MIME type is `text/html` or `application/xhtml+xml` and whose status is not 301, 302, 303, 307 or 308. Without a page or a document, the value is `undefined`.

### Request

| Field | Type | Example |
| --- | --- | --- |
| `request.method` | string | `request.method in ["GET", "POST"]` |
| `request.url` | url | `request.url startswith "https://"` |
| `request.httpVersion` | string | `request.httpVersion iequals "h2"` |
| `request.headers` | named list | `request.headers["authorization"] istartswith "bearer "` |
| `request.cookies` | named list | `request.cookies["sid"] == ""` |
| `request.queryString` | named list | `request.queryString["to"] startswith "https:"` |
| `request.postData.mimeType` | string | `request.postData.mimeType startswith "application/json"` |
| `request.postData.text` | string | `request.postData.text contains "query"` |
| `request.postData.params` | named list | `for any p in request.postData.params : (p.fileName iendswith ".exe")` |
| `request.headersSize` | number | `request.headersSize > 8KB` |
| `request.bodySize` | number | `request.bodySize > 1MB` |
| `request.mime` (lower case, no parameters) | string, derived | `request.mime == "application/json"` |
| `request.body` | body, derived | `request.body.json.user.role == "admin"` |
| `request.body.form` | named list, derived | `request.body.form["grant_type"] == "password"` |

### URL parts

These work on `request.url`, `response.redirectURL`, and the result of `url(string)`. All are derived. The examples use `https://api.shop.example:8443/v1/app.js?to=%2Fhome`.

| Part | Type | Value |
| --- | --- | --- |
| `.scheme` | string | `https` |
| `.userinfo` | string | Empty |
| `.host` (lower case, no trailing dot) | string | `api.shop.example` |
| `.site` (registrable domain, from the Public Suffix List) | string | `shop.example` |
| `.port` (the scheme’s default if absent) | number | `8443` |
| `.origin` | string | `https://api.shop.example:8443` |
| `.path` | string | `/v1/app.js` |
| `.segments` | list | `["v1", "app.js"]` |
| `.filename` | string | `app.js` |
| `.ext` (lower case) | string | `js` |
| `.query` | string | `to=%2Fhome` |
| `.fragment` | string | Empty |
| `.decoded` (whole URL, percent-decoded once) | string | `https://api.shop.example:8443/v1/app.js?to=/home` |

A host with no registrable domain, such as an IP address or `localhost`, is its own `.site`. `isThirdParty` therefore works on captures of local servers. A part that the URL does not have is `undefined` if it is `.scheme`, `.host`, `.site`, `.port` or `.origin`, and otherwise empty.

### Response

| Field | Type | Example |
| --- | --- | --- |
| `response.status` | number | `response.status in (500..599)` |
| `response.statusText` | string | `response.statusText iequals "forbidden"` |
| `response.httpVersion` | string | `response.httpVersion iequals "http/1.1"` |
| `response.headers` | named list | `response.headers.has("content-security-policy")` |
| `response.cookies` | named list | `for any c in response.cookies : (c.domain startswith ".")` |
| `response.redirectURL` | url | `response.redirectURL.scheme == "http"` |
| `response.headersSize` | number | `response.headersSize > 16KB` |
| `response.bodySize` (bytes on the wire) | number | `response.bodySize == 0` |
| `response.content.size` (bytes after decompression) | number | `response.content.size > 5MB` |
| `response.content.compression` (bytes saved) | number | `response.content.compression > 0` |
| `response.content.mimeType` | string | `response.content.mimeType contains "charset"` |
| `response.content.encoding` | string | `response.content.encoding == "base64"` |
| `response.content.text` (as stored) | string | `response.content.text startswith "<"` |
| `response.mime` (lower case, no parameters) | string, derived | `response.mime == "application/json"` |
| `response.body` (decoded) | body, derived | `response.body matches /<form/i` |

### Named lists and their items

Headers, cookies, query strings and form parameters share one interface:

| Expression | Result |
| --- | --- |
| `response.headers["server"]` | Value of the first item with that name, or `undefined` |
| `response.headers[0].name` | The first item in file order |
| `response.headers.has("server")` | Whether any item has that name |
| `response.headers.all("set-cookie")` | List of every value with that name |
| `count(response.headers)` | Number of items |

Header names ignore case. Cookie, query and parameter names do not. Use `.all()` for names that can repeat, such as `set-cookie`, because `["set-cookie"]` sees only the first.

| Item | Fields |
| --- | --- |
| Header, query string item | `name`, `value`, `comment` |
| Cookie | `name`, `value`, `path`, `domain`, `expires` (time), `httpOnly`, `secure`, `comment` |
| Form parameter | `name`, `value`, `fileName`, `contentType`, `comment` |

### Cache

`cache.beforeRequest` and `cache.afterRequest` describe the cached copy before and after the request. Both have the same fields.

| Field | Type | Example |
| --- | --- | --- |
| `cache.beforeRequest.expires` | time | `cache.beforeRequest.expires < startedDateTime` |
| `cache.beforeRequest.lastAccess` | time | `defined cache.beforeRequest.lastAccess` |
| `cache.beforeRequest.eTag` | string | `cache.afterRequest.eTag != cache.beforeRequest.eTag` |
| `cache.beforeRequest.hitCount` | number | `cache.beforeRequest.hitCount > 0` |

### Timings

All values are milliseconds. HAR counts `ssl` inside `connect`, so do not add the two.

| Field | Phase | Example |
| --- | --- | --- |
| `timings.blocked` | Waiting for a connection | `timings.blocked > 500ms` |
| `timings.dns` | Host name lookup | `timings.dns > 200ms` |
| `timings.connect` | Opening the connection | `timings.connect - timings.ssl > 100` |
| `timings.ssl` | TLS handshake | `timings.ssl > 300ms` |
| `timings.send` | Sending the request | `timings.send > 1s` |
| `timings.wait` | Waiting for the first byte | `timings.wait > 1s` |
| `timings.receive` | Reading the response | `timings.receive > 0.5 * time` |

### Vendor fields

HAR lets tools add fields whose names start with an underscore. HARK exposes all of them, as dynamic values, wherever they occur. If the name is not a valid HARK name, use brackets: `entry["_my-field"]`.

These are written by [Chrome DevTools](https://cdn.jsdelivr.net/npm/chrome-devtools-frontend@1.0.1593518/front_end/models/har/Log.ts). Other tools may omit them or use different values.

| Field | Contents | Example |
| --- | --- | --- |
| `_resourceType` | Resource type name | `_resourceType == "script"` |
| `_initiator` | `type`, `url`, `lineNumber`, `stack`, `requestId` | `_initiator.type == "parser"` |
| `_priority` | Fetch priority | `_priority == "High"` |
| `_fromCache` | `memory` or `disk` | `_fromCache in ["memory", "disk"]` |
| `_connectionId` | Connection ID | `defined _connectionId` |
| `_webSocketMessages` | List of `type`, `time`, `opcode`, `data` | `count(_webSocketMessages) > 100` |
| `response._transferSize` | Bytes transferred | `response._transferSize == 0` |
| `response._error` | Failure description | `defined response._error` |
| `response._fetchedViaServiceWorker` | bool | `response._fetchedViaServiceWorker == true` |
| `timings._blocked_queueing` | Queue time, ms | `timings._blocked_queueing > 1s` |

The format of `_webSocketMessages` is part of this standard, since Chrome, Playwright and mitmproxy all write it. `type` is `send` or `receive`, and Chrome also records connection errors as `error`. An `opcode` of 1 marks a text message, and 2 a binary one, whose `data` is Base64. Patterns that target `entry` or `_webSocketMessages` search the decoded bytes of a binary message, and offsets count bytes in them. If the data is not valid Base64, it is searched as stored. Reading `m.data` in a condition gives the stored text, so use `base64decode(m.data)` for a binary message. Files from tools with another format must be converted before scanning.

### Page and log

These are readable from an entry rule too.

| Field | Type |
| --- | --- |
| `page.id`, `page.title`, `page.comment` | string |
| `page.startedDateTime` | time |
| `page.pageTimings.onContentLoad`, `page.pageTimings.onLoad` | number, ms from the page’s start |
| `page.entries` | list of entries, derived |
| `page.document` | entry, derived. See `isThirdParty` under Entry. |
| `log.entries`, `log.pages` | lists of all entries and all pages |
| `log.version`, `log.comment` | string |
| `log.creator.name`, `log.creator.version` | string |
| `log.browser.name`, `log.browser.version` | string |

### Sanitized captures

Chrome can export a sanitized HAR, which removes the `Cookie`, `Authorization` and `Set-Cookie` headers and empties both cookie lists. A rule that tests for the absence of these, such as “no `Authorization` header”, will fire on every entry in such a file. Prefer rules that test for something present.

## Loops, sets and sequences

### Loops

```hark
for any c in response.cookies : ( c.name == "sid" )
for all e in entries : ( e.request.url.scheme == "https" )
for 3 h in response.headers : ( h.name istartswith "x-" )
for any key, value in response.body.json : ( key icontains "token" )
for any i in (0..2) : ( request.url.segments[i] == "admin" )
for any of ($a, $b*) : ( # in response.body > 5 )
```

With two names, a loop also gives the key of each item:

| Looping over | One name is | Two names are |
| --- | --- | --- |
| A list | The item | Its index, from 0, and the item |
| A named list, such as headers | The item, with `.name` and `.value` | Its name and its value |
| A JSON object | The value | Its key and its value |
| A range | The number | Compile error |

The last form loops over patterns. Inside it, `$`, `#`, `@` and `!` with no name refer to the current pattern.

| Quantifier | True when | On an empty list |
| --- | --- | --- |
| `any` | At least one item passes | false |
| `all` | Every item passes | **false** |
| `none` | No item passes | true |
| `N` | At least N items pass | true only if N is 0 |
| `N%` | At least N percent pass, rounded up to a whole item | false |

`all` is false on an empty list so that “all cookies are insecure” does not fire on a response with no cookies. This differs from standard logic. Where an empty list should pass, use `none` with the opposite test: `for none c in response.cookies : ( not (c.secure ?? false) )`. A loop over `undefined` is `undefined`, whatever the quantifier.

A loop goes through its items in order and stops as soon as its result is known.

### Naming a value

`with` evaluates an expression once and gives it a name:

```hark
with t = jwt(request.headers["authorization"]) : (
  t.header.alg iequals "none" or t.signature == ""
)
```

### Building lists

A comprehension filters a list and computes a value for each item. Items whose value is `undefined` are dropped.

```hark
[e.request.url.host for e in entries where e.response.status >= 400]
```

Combine it with a function to count or total: `sum([e.response.content.size for e in entries]) > 1MB`.

### Entry sets

In `page` and `log` scope, `select` names the entries that satisfy a predicate. The predicate is written as if for an entry rule, and the result is a list in file order.

```hark
select:
  login    = request.method == "POST" and request.url.path endswith "/login"
  outbound = to_other_company
condition:
  count(login) > 0 and
  for any o in outbound : ( o.request.body contains "session" )
```

A set is a list, not a boolean, so `login and outbound` is a compile error. Use `count(login) > 0`.

### Sequences

`a -> b` is true when some entry in `a` started before some entry in `b`. Longer chains need each step to start strictly after the one before, and a set may appear more than once:

```hark
failed -> failed -> failed -> success within 60s
```

`within` limits the time from the start of the first entry to the start of the last. Other entries may occur in between. An entry without a valid `startedDateTime` is never part of a sequence.

The first chain is the one whose first entry starts earliest and which then uses the earliest entry that fits each step. With `within`, it is the first such chain inside the limit.

A sequence tests order only. When the steps must also share a value, such as a token from one response reused in a later request, use nested loops, as in the `token_leaves_after_login` example.

### Evidence

A `page` or `log` match reports the entries that made it true:

- the entries that satisfy a loop, up to where it stops: the first for `any`, the first three for `3`, and every entry for `all`;
- the entries of the first chain that satisfies each `->`;
- entries that pass a comprehension’s `where`, or belong to a set passed to a function such as `count()`;
- the entries in which a pattern has a match, where the condition uses it without `in`, such as a bare `$a` or `#a`.

Nothing counts if it is inside `not`, in a false operand of `or`, in a loop or comprehension item that does not pass, or used only to build the list a loop runs over. A `none` loop and a reference to another rule add nothing.

The entries are listed in file order, each once. The list is empty if the condition used none of these.

## Built-in functions

A function returns `undefined` if any argument is `undefined` or cannot be converted. No function has side effects.

### Conversion

| Function | Returns |
| --- | --- |
| `url(s)` | A url, for strings such as an `Origin` header |
| `json(s)` | Parsed JSON, as a dynamic value |
| `jwt(s)` | The first JSON Web Token in the string, as `.header`, `.payload` and `.signature`. A token is three parts joined by dots, of which the first two are Base64 forms of JSON objects. The signature may be empty, and is **not** verified. |
| `datetime(s)` | A time, from ISO 8601 text. Without an offset it is UTC, and a date alone is midnight. |
| `urldecode(s)`, `base64decode(s)` | The decoded string. `urldecode` leaves `+` and invalid escapes as they are. `base64decode` accepts both alphabets, with or without padding. |
| `lower(s)` | ASCII lower case |

### Extraction

| Function | Returns |
| --- | --- |
| `jsonpath(s, "$..token")` | List of values matching an RFC 9535 JSONPath query. An empty list if none match. |
| `extract(s, /re/, n)` | Capture group `n` of the first match, where 0 is the whole match |

### Testing

| Function | True when |
| --- | --- |
| `in_domain(host, d)` | `host` equals `d` or is a subdomain of it, ignoring ASCII case and a trailing dot. `d` may be a list. |
| `in_cidr(ip, net)` | The address is in the network. `net` may be a list. IPv4 and IPv6 are accepted, with or without brackets. An IPv4-mapped address such as `::ffff:10.0.0.1` is in IPv4 networks. |

### Measuring

| Function | Returns |
| --- | --- |
| `len(s)` | Length in bytes |
| `count(list)` | Number of items |
| `entropy(s)` | Shannon entropy in bits per byte, 0 to 8 |
| `md5(s)`, `sha1(s)`, `sha256(s)` | Lower-case hex digest |
| `abs(n)` | Absolute value |
| `sum(list)`, `min(list)`, `max(list)` | As named. `min` and `max` of an empty list are `undefined`; `sum` is 0. |
| `mean(list)`, `stddev(list)` | Mean, and population standard deviation. `undefined` for an empty list. |
| `distinct(list)` | The list without duplicates, in first-seen order |
| `deltas(list)` | Differences between neighbors, one item shorter than the input |

## Bodies and decoding

HAR stores bodies in several forms. `request.body` and `response.body` give rules one consistent view, and patterns search that view.

### Response body

1. If `content.text` is absent, `response.body` is `undefined`. Many tools leave bodies out, so this is common.
2. If `content.encoding` is `base64`, decode it. If decoding fails, the body is `undefined` and the scanner emits a warning.
3. If the body was Base64 and `content.mimeType` declares a charset other than UTF-8, convert it to UTF-8. Leave it unchanged if the charset is unknown. A body stored as plain text needs no conversion, because JSON text is Unicode already.
4. Do not decompress. HAR writers store content after HTTP decompression.

### Request body

1. If `postData.text` is present, use it as UTF-8.
2. Otherwise, if `postData.params` is present, join the items as `application/x-www-form-urlencoded` text.
3. Otherwise, `request.body` is `undefined`.

### Structured access

- `.json` parses the body on first use, whatever the MIME type says. Invalid JSON gives `undefined`. Follow keys with dots or brackets: `response.body.json.items[0]["user-id"]`.
- `.form` uses `postData.params` if present, and otherwise parses the body as URL-encoded text. It has the same interface as `queryString`.

Offsets reported for a body count bytes in this decoded view, not in the HAR file.

## Match output

A scanner writes one JSON object each time a rule matches an item, which is an entry, a page or the log. This is the result of running `bearer_token_in_url` from the overview against a two-entry capture. Entry 1 requests `https://stats.example.net/p.gif?t=eyJhbGci…` from a page on `shop.example`.

```json
{
  "rule": "bearer_token_in_url",
  "scope": "entry",
  "tags": ["secret"],
  "meta": { "severity": "high" },
  "entries": [1],
  "matches": [
    {
      "pattern": "$jwt",
      "entry": 1,
      "target": "request.url",
      "offset": 34,
      "length": 42,
      "text": "sha256:a10223673760e336"
    }
  ]
}
```

| Field | Contents |
| --- | --- |
| `entries` | The matching entry, or the evidence entries for `page` and `log` rules |
| `page` | The page’s `id`, for `page` rules only. Left out if the page has none. |
| `matches` | Every match of every pattern that is not `private`, in the pattern’s own targets. For `page` and `log` rules this covers every entry in scope, not only those in `entries`. Ordered by pattern as declared, then by entry, then by target as listed in the pattern, then by position. |
| `target` | Path of the buffer, with an index where needed, such as `request.headers[3]`. A lookup by name gives the path of the value, `request.headers[3].value`, and a WebSocket message that of its data, `_webSocketMessages[3].data`. |
| `text` | The matched bytes. With `redact`, the first 16 hex digits of their SHA-256. |

Matched bytes that are not valid UTF-8 are written as Base64, with `"textEncoding": "base64"` added.

HAR files often contain live credentials. A scanner should offer an option that redacts every pattern. A redacted hash still lets two reports be compared, but a short or guessable value can be recovered from it.

## Errors and limits

| Kind | Examples | Result |
| --- | --- | --- |
| Compile error | Unknown field, function or pattern; mismatched types; a non-boolean condition; `select` in entry scope; reserved word used as a name | The rule file is rejected, with line and column |
| Compile warning | Unused pattern; `["set-cookie"]` lookup; a pattern with no fixed bytes to search for | Reported, and the scan continues |
| Bad data | Missing field, invalid JSON, malformed date | `undefined` |
| Limit reached | Any limit below | The rule’s result for that item is `error`, never a silent “no match” |
| File error | Not JSON; no `log.entries`; nested more deeply than the JSON limit | The file is not scanned |

Implementations must let the host set these limits. Suggested defaults:

| Limit | Default |
| --- | --- |
| Decoded body searched | 32 MB |
| Matches per pattern per entry | 100,000 |
| Expression steps per rule per item | 10,000,000 |
| Loop nesting | 4 |
| JSON nesting | 128 |
| Include depth | 16 |

A value equal to the limit is allowed. A limit counts only when it is reached: an operand that `and` or `or` skips cannot cause an error. When a rule matches, though, every pattern that is not `private` is searched for the report.

Matches beyond the limit are an error, not a shorter list, because `#a` and the report would otherwise be wrong without saying so.

Loop nesting is counted in the text of the rule, and comprehensions are loops. An implementation must accept expressions nested 32 deep and chains of 32 rule references, and may reject deeper ones with a compile error.

### Left to the implementation

Implementations may differ in these:

- what one expression step is, as long as the work a rule can do stays in proportion to the limit. A rule near this limit may therefore reach it in one implementation and not in another;
- the wording of errors and warnings, and how they and rule errors are delivered. A rule error must name the rule, the item and the limit;
- the order of members in a JSON object, and whitespace;
- how the host sets limits, external values and extensions;
- which extensions exist. None is part of this standard, so a rule file that must work everywhere imports none. An extension that runs YARA rules on a body, for instance, brings its own engine, version and running time, which this standard cannot promise anything about.

Everything else that decides which rules match, or what a match reports, is part of the standard.

### Conformance levels

- **Level 1, Entry:** everything except `page` and `log` scope, `select`, `->` and comprehensions.
- **Level 2, Full:** the whole language.

A Level 1 implementation must reject Level 2 rules with a compile error rather than skip them.

The [conformance suite](https://github.com/hypertext-instruments/hark/blob/main/conformance/README.md) has test cases for both levels, as plain data that any implementation can run.

## Formal grammar

The notation is W3C-style EBNF. Lower-case names are grammar rules. Upper-case names are tokens, defined by regular expressions. Whitespace and comments may appear between any two tokens.

```
file        ::= item*
item        ::= "include" STRING | "import" STRING | const | external | rule
const       ::= "const" NAME "=" expr
external    ::= "external" ("string" | "number" | "bool" | "list") NAME ("=" expr)?

rule        ::= ("private" | "global")* "rule" NAME (":" NAME+)?
                "{" meta? scope? patterns? select? condition "}"
meta        ::= "meta" ":" (NAME "=" ("-"? NUMBER | STRING | BOOL))+
scope       ::= "scope" ":" ("entry" | "page" | "log")
patterns    ::= "patterns" ":" pattern+
pattern     ::= PATTERN_ID "=" (STRING | REGEX | HEX) modifier* ("in" path ("," path)*)?
modifier    ::= "nocase" | "fullword" | "wide" | "ascii" | "base64" | "base64url"
              | "urlenc" | "hexenc" | "private" | "redact"
              | "xor" ("(" NUMBER "-" NUMBER ")")?
select      ::= "select" ":" (NAME "=" expr)+
condition   ::= "condition" ":" expr

expr        ::= and_expr ("or" and_expr)*
and_expr    ::= not_expr ("and" not_expr)*
not_expr    ::= ("not" | "defined") not_expr | comparison
comparison  ::= sum (compare_op sum | "in" (sum | range))?
compare_op  ::= "==" | "!=" | "<" | "<=" | ">" | ">=" | "matches"
              | "contains" | "icontains" | "startswith" | "istartswith"
              | "endswith" | "iendswith" | "iequals"
sum         ::= product (("+" | "-") product)*
product     ::= fallback (("*" | "\\") fallback)*
fallback    ::= unary ("??" fallback)?
unary       ::= "-" unary | primary
primary     ::= STRING | NUMBER | BOOL | REGEX | path | pattern_test | of_expr
              | for_expr | sequence | with_expr | list | "(" expr ")"

path        ::= NAME call? ("." NAME call? | "[" expr "]")*
call        ::= "(" (expr ("," expr)*)? ")"
list        ::= "[" (expr ("," expr)*)? "]"
              | "[" expr "for" NAME "in" sum ("where" expr)? "]"
range       ::= "(" sum ".." sum ")"

pattern_test ::= PATTERN_ID ("in" path)? ("at" (unary | range))?
               | COUNT_ID ("in" path)?
               | (OFFSET_ID | LENGTH_ID) ("[" expr "]")?
of_expr     ::= quantifier "of" pattern_set ("in" path)?
for_expr    ::= "for" quantifier "of" pattern_set ":" "(" expr ")"
              | "for" quantifier NAME ("," NAME)? "in" (sum | range) ":" "(" expr ")"
quantifier  ::= "any" | "all" | "none" | NUMBER "%"?
pattern_set ::= "them" | "(" set_item ("," set_item)* ")"
set_item    ::= PATTERN_ID | PATTERN_WILD
sequence    ::= NAME ("->" NAME)+ ("within" sum)?
with_expr   ::= "with" NAME "=" expr ("," NAME "=" expr)* ":" "(" expr ")"

NAME         ::= /[A-Za-z_][A-Za-z0-9_]*/
PATTERN_ID   ::= /\$[A-Za-z0-9_]*/
PATTERN_WILD ::= /\$[A-Za-z0-9_]*\*/
COUNT_ID     ::= /#[A-Za-z0-9_]*/
OFFSET_ID    ::= /@[A-Za-z0-9_]*/
LENGTH_ID    ::= /!(?!=)[A-Za-z0-9_]*/
BOOL         ::= /(true|false)\b/
NUMBER       ::= /0x[0-9A-Fa-f]+|[0-9]+(\.[0-9]+)?(ms|s|m|h|d|KB|MB)?/
STRING       ::= /"(\\.|[^"\\\n])*"/
REGEX        ::= /\/(?![\/*])(\\.|[^\/\\\n])+\/[ism]*/
HEX          ::= /\{[0-9A-Fa-f?~|()\[\]\s-]+\}/
COMMENT      ::= /\/\/[^\n]*/ | /\/\*(.|\n)*?\*\//
```

Four points for parser authors:

- `NAME` does not match a reserved word, except after a dot. At the start of a `path` it also matches `entry`, `page` and `log`.
- `HEX` is recognized only directly after `=` in the `patterns` section, so `{` is otherwise a brace.
- After `$a` or `#a`, `in` always introduces a search target. Write `(#a) in [1, 2]` to test the count.
- The grammar is LALR(1) if ties are resolved by shifting.

## Example rules

These 15 rules form one file, [rules/examples.hark](https://github.com/hypertext-instruments/hark/blob/main/rules/examples.hark), together with the declarations and two helper rules that come first.

```hark
const STATIC = ["js", "css", "woff2", "png", "jpg", "svg", "webp"]
external list OWN_DOMAINS = ["shop.example"]

// Skip requests that were blocked or never finished
global private rule completed_only {
  condition:
    response.status > 0
}

private rule to_other_company {
  condition:
    not in_domain(request.url.host, OWN_DOMAINS)
}
```

### Security: one entry

**Exposed cloud key.** Searches the whole entry, skips Amazon’s documentation key, and hides the match.

```hark
rule aws_key_exposed : secret cloud {
  meta:
    description = "AWS access key ID sent or received in clear text"
    severity = "critical"
  patterns:
    $id = /\b(AKIA|ASIA)[0-9A-Z]{16}\b/ redact
    $doc = "AKIAIOSFODNN7EXAMPLE"
  condition:
    $id and not $doc
}
```

**Weak session cookie.** Uses `??` because both flags are optional in HAR.

```hark
rule weak_session_cookie : cookie hardening {
  condition:
    request.url.scheme == "https" and
    for any c in response.cookies : (
      c.name matches /(sess|auth|token|sid)/i and
      (not (c.secure ?? false) or not (c.httpOnly ?? false))
    )
}
```

**Unsigned token.** Decodes the JSON Web Token in the `Authorization` header.

```hark
rule jwt_alg_none : auth {
  condition:
    with t = jwt(request.headers["authorization"]) : (
      t.header.alg iequals "none" or t.signature == ""
    )
}
```

**Permissive CORS.** Compares a response header with a request header.

```hark
rule cors_reflects_origin : cors {
  condition:
    response.headers["access-control-allow-credentials"] iequals "true" and
    response.headers["access-control-allow-origin"] == request.headers["origin"] and
    not in_domain(url(request.headers["origin"]).host, OWN_DOMAINS)
}
```

**Open redirect.** A query parameter decides where the response sends the browser.

```hark
rule open_redirect : redirect {
  condition:
    response.status in (300..399) and
    not in_domain(response.redirectURL.host, OWN_DOMAINS) and
    for any q in request.queryString : (
      q.value matches /^(https?:)?\/\// and
      response.redirectURL startswith q.value
    )
}
```

**Program disguised as an image.** Byte patterns on the decoded body, checked against the declared type.

```hark
rule executable_as_image : malware {
  patterns:
    $mz  = { 4D 5A [58] ?? ?? 00 00 } in response.body
    $elf = { 7F 45 4C 46 (01 | 02) } in response.body
  condition:
    response.mime startswith "image/" and
    ($mz at 0 or $elf at 0)
}
```

**Card skimmer.** Looks for payment field names, plain or Base64-encoded, sent to another company.

```hark
rule card_skimmer : exfil {
  patterns:
    $f1 = "cardnumber" base64
    $f2 = "cc_number" base64
    $f3 = "cvv" base64
    $raw = /"?(card_?number|cc_?num)"?\s*[=:]/i
  condition:
    to_other_company and
    request.method != "OPTIONS" and
    any of them in request
}
```

**Password over WebSocket.** Parses each outgoing message as JSON.

```hark
rule websocket_sends_password : websocket {
  condition:
    for any m in _webSocketMessages : (
      m.type == "send" and defined json(m.data).password
    )
}
```

### Performance: one entry

**Slow server.** Most of the elapsed time was spent waiting, and there was no cached copy.

```hark
rule slow_backend : performance {
  condition:
    timings.wait > 1s and
    timings.wait > 0.8 * time and
    not defined cache.beforeRequest.lastAccess
}
```

**Large asset that cannot be cached.**

```hark
rule uncacheable_asset : performance {
  condition:
    request.url.ext in STATIC and
    response.status == 200 and
    response.content.size > 100KB and
    (not response.headers.has("cache-control") or
     response.headers["cache-control"] matches /no-store|max-age=0\b/i)
}
```

**Third-party script in the page’s HTML.** Relies on Chrome’s vendor fields.

```hark
rule parser_blocking_third_party : performance vendor {
  condition:
    isThirdParty and
    _resourceType == "script" and
    _initiator.type == "parser" and
    _priority in ["High", "VeryHigh"]
}
```

### Page scope

**Page over budget.** Combines load time, total weight and tracker count.

```hark
rule page_over_budget : performance {
  scope: page
  select:
    tracker = isThirdParty and request.url.path matches /(pixel|collect|beacon)/i
  condition:
    page.pageTimings.onLoad > 3s and
    sum([e.response.content.size for e in entries]) > 1MB and
    count(tracker) >= 2
}
```

### Log scope: relating entries

**Token leaves after login.** Takes the token from a login response, then looks for the same value in a later request to another company.

```hark
rule token_leaves_after_login : exfil correlation {
  scope: log
  select:
    login = request.method == "POST" and request.url.path matches /\/(login|token)$/
    outbound = to_other_company
  condition:
    for any l in login : (
      for any t in jsonpath(l.response.body, "$..access_token") : (
        for any o in outbound : (
          o.startedDateTime - l.endedDateTime in (0..30s) and
          (o.request.url.decoded contains t or o.request.body contains t)
        )
      )
    )
}
```

**Regular beacon.** Six or more small requests to one host, at nearly even intervals.

```hark
rule regular_beacon : c2 {
  scope: log
  select:
    ping = to_other_company and response.content.size < 1KB
  condition:
    for any host in distinct([p.request.url.host for p in ping]) : (
      with gaps = deltas([p.startedDateTime.epoch for p in ping where p.request.url.host == host]) : (
        count(gaps) >= 5 and
        mean(gaps) > 5s and
        stddev(gaps) < 0.1 * mean(gaps)
      )
    )
}
```

**Password guessing.** Three failures and then a success, using a sequence.

```hark
rule password_guessing : auth correlation {
  scope: log
  select:
    failed  = request.url.path endswith "/login" and response.status in [401, 403]
    success = request.url.path endswith "/login" and response.status in (200..399)
  condition:
    failed -> failed -> failed -> success within 60s
}
```

## Sources

- [HTTP Archive (HAR) format](https://webperfwg.org/specs/HAR/Overview.html), an abandoned W3C draft that is still a convenient copy of the HAR 1.2 field definitions
- [Writing rules](https://virustotal.github.io/yara-x/docs/writing_rules/) and [Differences with YARA](https://virustotal.github.io/yara-x/docs/writing_rules/differences-with-yara/), YARA-X documentation
- [Chrome DevTools HAR exporter source](https://cdn.jsdelivr.net/npm/chrome-devtools-frontend@1.0.1593518/front_end/models/har/Log.ts), for vendor fields and sanitizing
- [Playwright](https://github.com/microsoft/playwright/blob/main/packages/playwright-core/src/server/har/harTracer.ts) and [mitmproxy](https://github.com/mitmproxy/mitmproxy/blob/main/mitmproxy/addons/savehar.py) HAR exporter sources, for WebSocket messages
