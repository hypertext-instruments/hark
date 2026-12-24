# Conditions

A condition is one expression that is true or false. This page has what you need most often. Each
line in the examples is a condition of its own.

## Fields

Write fields as the HAR file has them:

```hark,conditions
request.method == "POST"
response.status == 404
response.content.size > 1MB
timings.wait > 500ms
```

`KB` and `MB` give bytes. `ms`, `s`, `m`, `h` and `d` give milliseconds, the unit of every time in
a HAR file.

HARK adds some fields that save work:

```hark,conditions
request.url.host == "shop.example"
request.url.ext in ["js", "css"]
response.mime == "application/json"
isThirdParty
```

- `request.url` has parts such as `.host`, `.path`, `.ext` and `.query`.
- `request.mime` and `response.mime` are the type of the body, in lower case and without
  `; charset=...`.
- `isThirdParty` says whether the request went to another site than its page.

The specification lists [every field](../specification.md#entry-field-reference) and
[every part of a URL](../specification.md#url-parts). Fields that a browser adds, which start with
an underscore, work too:

```hark,conditions
_resourceType == "script"
```

## Combining tests

```hark,conditions
response.status == 200 and response.mime == "text/html"
response.status == 401 or response.status == 403
not isThirdParty
(isThirdParty or time > 2s) and request.method == "POST"
```

`and` binds tighter than `or`. Use parentheses where a reader might wonder.

Two comparisons cannot be chained. Use a range, which includes both ends:

```hark,conditions
response.status in (500..599)
request.method in ["PUT", "PATCH", "DELETE"]
```

## Text

| Operator | Ignoring case | True if |
| --- | --- | --- |
| `==` | `iequals` | Both are the same |
| `contains` | `icontains` | The right side is somewhere in the left |
| `startswith` | `istartswith` | The left side begins with the right |
| `endswith` | `iendswith` | The left side ends with the right |
| `matches` | `/.../i` | The regular expression is found |

```hark,conditions
request.url.path startswith "/api/"
request.url.path matches /^\/v\d+\/users$/
response.headers["server"] icontains "nginx"
```

`matches` finds the expression anywhere in the text. Begin it with `^` and end it with `$` to match
all of it.

To test a domain, use `in_domain`. `"evilshop.example" endswith "shop.example"` is true, but
`in_domain` is not fooled:

```hark,conditions
in_domain(request.url.host, "shop.example")
in_domain(request.url.host, ["shop.example", "shop.test"])
```

## Headers, cookies and parameters

Look them up by name:

```hark,conditions
response.headers["content-type"] startswith "text/html"
request.cookies["theme"] == "dark"
request.queryString["page"] == "home"
```

- The names of headers ignore case. The names of cookies and parameters do not.
- `["name"]` gives the first one. `.all("name")` gives a list of all of them, for headers
  that can repeat, such as `set-cookie`.
- `.has("name")` says whether there is one:

```hark,conditions
not response.headers.has("strict-transport-security")
count(response.headers.all("set-cookie")) > 5
```

## Calculating

`+`, `-` and `*` work as usual. Division is written `\`, because `/` begins a regular expression:

```hark,conditions
timings.wait > 0.8 * time
timings.wait \ time > 0.8
```

## Functions

| To do this | Use |
| --- | --- |
| Test a domain or an address | `in_domain`, `in_cidr` |
| Count, add up or compare a list | `count`, `sum`, `min`, `max`, `mean` |
| Measure text | `len`, `entropy` |
| Decode text | `base64decode`, `urldecode`, `lower` |
| Take text apart | `url`, `json`, `jwt`, `datetime`, `extract`, `jsonpath` |
| Compute a hash | `md5`, `sha1`, `sha256` |

```hark,conditions
in_cidr(serverIPAddress, ["10.0.0.0/8", "192.168.0.0/16"])
entropy(request.url.query) > 4.5 and len(request.url.query) > 100
```

The specification describes [every function](../specification.md#built-in-functions).
