# Functions

This page lists every function. Below each table are conditions that use them.

If a function gets a value that is [missing](../rules/missing.md) or that it cannot use, its result
is `undefined`. Where a function takes text, it also takes a URL or a body.

## Domains and addresses

<!-- functions: in_domain in_cidr -->
| Function | Gives | Result |
| --- | --- | --- |
| `in_domain(host, domains)` | bool | Whether the host is one of the domains or a subdomain of one. Takes one domain or a list. |
| `in_cidr(ip, networks)` | bool | Whether the address is in one of the networks. Takes one network or a list. |
<!-- end -->

```hark,conditions
in_domain(request.url.host, "shop.example")
not in_domain(request.url.host, ["shop.example", "shop.test"])
in_cidr(serverIPAddress, ["10.0.0.0/8", "fd00::/8"])
```

## Reading text as something else

<!-- functions: url json jwt datetime -->
| Function | Gives | Result |
| --- | --- | --- |
| `url(text)` | url | A URL, for a string such as an `Origin` header. |
| `json(text)` | dynamic | The string parsed as JSON. |
| `jwt(text)` | object | The first JSON Web Token in the string. Its signature is **not** verified. |
| `datetime(text)` | time | A time, from ISO 8601 text. Without an offset it is UTC. |
<!-- end -->

```hark,conditions
url(request.headers["referer"]).host == "search.example"
json(request.cookies["settings"]).theme == "dark"
jwt(request.headers["authorization"]).payload.role == "admin"
startedDateTime < datetime("2026-03-01")
```

`url` gives the [parts of a URL](fields.md#parts-of-a-url), and `datetime` those of
[a time](fields.md#parts-of-a-time). `jwt` gives these:

<!-- table: jwt -->
| Field | Type | What it is |
| --- | --- | --- |
| `.header` | dynamic | The header, as JSON. |
| `.payload` | dynamic | The claims, as JSON. |
| `.signature` | string | The signature, still encoded. It is **not** verified. |
<!-- end -->

```hark,conditions
jwt(request.headers["authorization"]).header.alg iequals "none"
jwt(request.headers["authorization"]).payload.sub == "42"
jwt(request.headers["authorization"]).signature == ""
```

## Finding a part

<!-- functions: extract jsonpath -->
| Function | Gives | Result |
| --- | --- | --- |
| `extract(text, regex, group)` | string | A capture group of the first match, where 0 is the whole match. |
| `jsonpath(text, query)` | list | The values that match a JSONPath query such as `"$..token"`. |
<!-- end -->

```hark,conditions
extract(response.body, /"version":"(\d+)\./, 1) == "2"
count(jsonpath(response.body, "$..password")) > 0
```

## Decoding

<!-- functions: urldecode base64decode lower -->
| Function | Gives | Result |
| --- | --- | --- |
| `urldecode(text)` | string | The string with `%XX` decoded. `+` stays as it is. |
| `base64decode(text)` | string | The decoded string. Accepts both alphabets, with or without padding. |
| `lower(text)` | string | The string in ASCII lower case. |
<!-- end -->

```hark,conditions
urldecode(request.queryString["next"]) startswith "//"
base64decode(request.queryString["data"]) contains "password"
lower(request.url.path) in ["/admin", "/login"]
```

To compare without regard to case, `iequals` is shorter than `lower`. To find encoded text anywhere,
use a pattern with a [modifier](../rules/patterns.md#modifiers).

## Measuring text

<!-- functions: len entropy -->
| Function | Gives | Result |
| --- | --- | --- |
| `len(text)` | number | The length in bytes. Count the items of a list with `count()`. |
| `entropy(text)` | number | Shannon entropy in bits per byte, 0 to 8. |
<!-- end -->

```hark,conditions
len(request.url) > 2000
entropy(request.url.query) > 4.5
```

A long text of random or encrypted data has a high entropy: nearly 6 as Base64, and nearly 8 as plain
bytes. English has between 4 and 5.

## Hashes

<!-- functions: md5 sha1 sha256 -->
| Function | Gives | Result |
| --- | --- | --- |
| `md5(text)` | string | The MD5 digest, as lower-case hex. |
| `sha1(text)` | string | The SHA-1 digest, as lower-case hex. |
| `sha256(text)` | string | The SHA-256 digest, as lower-case hex. |
<!-- end -->

```hark,conditions
md5(response.body) == "d41d8cd98f00b204e9800998ecf8427e"
sha1(response.body) == "da39a3ee5e6b4b0d3255bfef95601890afd80709"
request.url contains sha256("ana@shop.example")
```

## Lists

<!-- functions: count sum min max mean stddev distinct deltas -->
| Function | Gives | Result |
| --- | --- | --- |
| `count(list)` | number | The number of items. |
| `sum(list)` | number | The sum, 0 for an empty list. |
| `min(list)` | number or time | The smallest item. `undefined` for an empty list. |
| `max(list)` | number or time | The largest item. `undefined` for an empty list. |
| `mean(list)` | number | The mean. `undefined` for an empty list. |
| `stddev(list)` | number | The population standard deviation. `undefined` for an empty list. |
| `distinct(list)` | list | The list without duplicates, in first-seen order. |
| `deltas(list)` | list | The differences between neighbors, one item fewer than the list. |
<!-- end -->

```hark,conditions
count(response.cookies) > 10
sum([e.response.content.size for e in page.entries]) > 5MB
time == max([e.time for e in page.entries])
startedDateTime == min([e.startedDateTime for e in log.entries])
time > 3 * mean([e.time for e in page.entries])
stddev([e.time for e in page.entries]) > 1s
count(distinct([e.request.url.host for e in page.entries])) > 30
max(deltas([e.startedDateTime for e in page.entries])) > 10s
```

## Numbers

<!-- functions: abs -->
| Function | Gives | Result |
| --- | --- | --- |
| `abs(number)` | number | The absolute value. |
<!-- end -->

```hark,conditions
abs(response.content.size - response.bodySize) > 1MB
```
