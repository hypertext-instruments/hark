# Fields

This page lists every field that a rule can use. Below each table are conditions that use its
fields.

A field that the file does not have is [missing](../rules/missing.md), and so is a size or a time of
`-1`. “Computed by HARK” means that the field is not in the file. Every object can also have a
`comment`, which is a string.

| Type | What it is |
| --- | --- |
| string | Text |
| number | A number. Sizes are in bytes, and times in milliseconds. |
| bool | `true` or `false` |
| time | A point in time. It has [parts](#parts-of-a-time). |
| url | A string that also has [parts](#parts-of-a-url) |
| body | A string that also has [views](#views-of-a-body) |
| named list | [Headers, cookies or parameters](#headers-cookies-and-parameters), to look up by name |
| list | Several values, to count or to [loop over](../rules/loops.md) |
| dynamic | Anything that JSON can hold |
| object, entry, page | Has fields of its own, listed below |

## The entry

In a rule about an entry, write these as they are. In a loop over entries, put the name of the
variable before them, as in `e.time`.

<!-- table: entry -->
| Field | Type | What it is |
| --- | --- | --- |
| `index` | number | The entry's position in the file, from 0. Computed by HARK. |
| `pageref` | string | The `id` of the page that the entry belongs to. |
| `page` | page | The page that the entry belongs to. Computed by HARK. |
| `startedDateTime` | time | When the request started. |
| `endedDateTime` | time | When the response ended: `startedDateTime` plus `time`. Computed by HARK. |
| `time` | number | Total elapsed time in milliseconds. |
| `request` | object | What was sent. |
| `response` | object | What came back. |
| `cache` | object | The cached copy, before and after the request. |
| `timings` | object | How long each phase took. |
| `serverIPAddress` | string | The IP address of the server. |
| `connection` | string | The ID of the connection, such as its port. |
| `isThirdParty` | bool | Whether it went to another site than its page. `undefined` without a page. Computed by HARK. |
<!-- end -->

```hark,conditions
index < 50
pageref == "page_1"
page.title contains "Shop"
startedDateTime >= datetime("2026-03-01T00:00:00Z")
endedDateTime - startedDateTime > 2s
time > 2s
request.method == "GET"
response.status == 200
defined cache.beforeRequest
timings.wait > 1s
in_cidr(serverIPAddress, "10.0.0.0/8")
connection == "443"
isThirdParty
```

## The request

<!-- table: request -->
| Field | Type | What it is |
| --- | --- | --- |
| `request.method` | string | The method, such as `GET`. |
| `request.url` | url | The URL. Works as a string, and has parts such as `.host`. |
| `request.httpVersion` | string | The version of HTTP. |
| `request.headers` | named list | The headers. Names ignore case. |
| `request.cookies` | named list | The cookies sent. |
| `request.queryString` | named list | The parameters in the URL. |
| `request.postData` | object | The body, as it is stored. |
| `request.headersSize` | number | Bytes in the headers. |
| `request.bodySize` | number | Bytes in the body. |
| `request.mime` | string | The body's MIME type, in lower case and without parameters. Computed by HARK. |
| `request.body` | body | The body. Works as a string, and has `.json` and `.form`. Computed by HARK. |
<!-- end -->

```hark,conditions
request.method in ["POST", "PUT"]
request.url startswith "https://api."
request.httpVersion iequals "http/1.1"
request.headers["authorization"] istartswith "bearer "
request.cookies.has("sid")
request.queryString["page"] == "home"
request.postData.mimeType contains "charset"
request.headersSize > 8KB
request.bodySize > 1MB
request.mime == "application/json"
request.body contains "password"
```

`request.postData` has the body as the file stores it. `request.body` and `request.mime` are
easier to use.

<!-- table: request.postData -->
| Field | Type | What it is |
| --- | --- | --- |
| `request.postData.mimeType` | string | The MIME type, as it is stored. |
| `request.postData.text` | string | The body, as it is stored. |
| `request.postData.params` | named list | The parameters of a form. |
<!-- end -->

```hark,conditions
request.postData.mimeType startswith "multipart/form-data"
request.postData.text contains "query"
for any p in request.postData.params : (p.fileName iendswith ".exe")
```

## The response

<!-- table: response -->
| Field | Type | What it is |
| --- | --- | --- |
| `response.status` | number | The status code, such as `404`. |
| `response.statusText` | string | The text after the status code. |
| `response.httpVersion` | string | The version of HTTP. |
| `response.headers` | named list | The headers. Names ignore case. |
| `response.cookies` | named list | The cookies set. |
| `response.redirectURL` | url | Where a redirect leads. Works as a string, and has parts such as `.host`. |
| `response.headersSize` | number | Bytes in the headers. |
| `response.bodySize` | number | Bytes in the body on the wire. |
| `response.content` | object | The body, as it is stored. |
| `response.mime` | string | The body's MIME type, in lower case and without parameters. Computed by HARK. |
| `response.body` | body | The decoded body. Works as a string, and has `.json` and `.form`. Computed by HARK. |
<!-- end -->

```hark,conditions
response.status in (500..599)
response.statusText iequals "forbidden"
response.httpVersion == "h3"
not response.headers.has("content-security-policy")
count(response.cookies) > 10
response.redirectURL.scheme == "http"
response.headersSize > 16KB
response.bodySize == 0
response.content.size > 5MB
response.mime == "text/html"
response.body matches /<form/i
```

`response.content` has the body as the file stores it:

<!-- table: response.content -->
| Field | Type | What it is |
| --- | --- | --- |
| `response.content.size` | number | Bytes in the body after decompression. |
| `response.content.compression` | number | Bytes that compression saved. |
| `response.content.mimeType` | string | The MIME type, as it is stored. |
| `response.content.encoding` | string | How `text` is encoded, such as `base64`. |
| `response.content.text` | string | The body, as it is stored. `response.body` is decoded. |
<!-- end -->

```hark,conditions
response.content.size > 1MB
response.content.compression > 0
response.content.mimeType contains "charset=utf-8"
response.content.encoding == "base64"
response.content.text startswith "<"
```

## Headers, cookies and parameters

These are the named lists:

| Expression | Gives |
| --- | --- |
| `response.headers["server"]` | The value of the first item with that name |
| `response.headers.all("set-cookie")` | A list of all values with that name |
| `response.headers.has("server")` | Whether there is an item with that name |
| `response.headers[0]` | The first item |

The names of headers ignore case. The others do not. In a loop, an item has these fields:

<!-- table: header -->
| Field | Type | What it is |
| --- | --- | --- |
| `.name` | string | The name. |
| `.value` | string | The value. |
<!-- end -->

```hark,conditions
for any h in request.headers : (h.name istartswith "x-" and len(h.value) > 1KB)
```

A parameter in `request.queryString` has the same two. A cookie has more:

<!-- table: cookie -->
| Field | Type | What it is |
| --- | --- | --- |
| `.name` | string | The name. |
| `.value` | string | The value. |
| `.path` | string | The path that the cookie is for. |
| `.domain` | string | The domain that the cookie is for. |
| `.expires` | time | When the cookie expires. |
| `.httpOnly` | bool | Whether scripts cannot read the cookie. Often missing, so test `c.httpOnly ?? false`. |
| `.secure` | bool | Whether the cookie is only sent over HTTPS. Often missing, so test `c.secure ?? false`. |
<!-- end -->

```hark,conditions
for any c in response.cookies : (c.name == "sid" and c.value == "")
for any c in response.cookies : (c.path == "/" and c.domain startswith ".")
for any c in response.cookies : (c.expires - startedDateTime > 365d)
for any c in response.cookies : (not (c.secure ?? false) or not (c.httpOnly ?? false))
```

So does a parameter of a form, in `request.body.form` or `request.postData.params`:

<!-- table: parameter -->
| Field | Type | What it is |
| --- | --- | --- |
| `.name` | string | The name. |
| `.value` | string | The value. |
| `.fileName` | string | The name of an uploaded file. |
| `.contentType` | string | The MIME type of an uploaded file. |
<!-- end -->

```hark,conditions
for any p in request.body.form : (p.name == "photo" and p.value == "")
for any p in request.body.form : (p.fileName endswith ".php" and p.contentType == "image/png")
```

## Parts of a URL

These work on `request.url`, on `response.redirectURL`, and on what the function `url` gives:

<!-- table: url -->
| Field | Type | What it is |
| --- | --- | --- |
| `.scheme` | string | The scheme, such as `https`. |
| `.userinfo` | string | The user name and password, or empty. |
| `.host` | string | The host, in lower case and without a trailing dot. |
| `.site` | string | The registrable domain: `shop.example` for `api.shop.example`. |
| `.port` | number | The port, or the scheme's default. |
| `.origin` | string | The scheme, host and port. |
| `.path` | string | The path, such as `/v1/app.js`. |
| `.segments` | list | The parts of the path between slashes. |
| `.filename` | string | The last part of the path. |
| `.ext` | string | The extension of the file name, in lower case and without a dot. |
| `.query` | string | The query string, without `?`. |
| `.fragment` | string | What follows `#`. |
| `.decoded` | string | The whole URL, percent-decoded once. |
<!-- end -->

```hark,conditions
request.url.scheme == "http"
request.url.userinfo != ""
request.url.host == "api.shop.example"
request.url.site == "shop.example"
not (request.url.port in [80, 443])
request.url.origin == "https://shop.example"
request.url.path startswith "/v1/"
"admin" in request.url.segments
request.url.filename == "app.js"
request.url.ext in ["js", "css"]
len(request.url.query) > 1000
request.url.fragment == ""
request.url.decoded contains "../"
```

## Views of a body

These work on `request.body` and `response.body`. [Bodies and tokens](../rules/bodies.md) explains
them.

<!-- table: body -->
| Field | Type | What it is |
| --- | --- | --- |
| `.json` | dynamic | The body as JSON, or `undefined` if it is not. |
| `.form` | named list | The body as a form, looked up like `queryString`. |
<!-- end -->

```hark,conditions
response.body.json.user.role == "admin"
request.body.form["grant_type"] == "password"
```

## Parts of a time

<!-- table: time -->
| Field | Type | What it is |
| --- | --- | --- |
| `.epoch` | number | Milliseconds since 1970. |
| `.hour` | number | The hour, 0 to 23, in the timestamp's own offset. |
| `.weekday` | number | 1 for Monday to 7 for Sunday. |
| `.date` | string | The date, such as `2026-03-01`. |
<!-- end -->

```hark,conditions
startedDateTime.epoch \ 1000 > 1772357400
startedDateTime.hour in (0..5)
startedDateTime.weekday in [6, 7]
startedDateTime.date == "2026-03-01"
```

Subtract one time from another to get the milliseconds between them.

## Timings

`ssl` is a part of `connect`, so do not add the two.

<!-- table: timings -->
| Field | Type | What it is |
| --- | --- | --- |
| `timings.blocked` | number | Milliseconds waiting for a connection. |
| `timings.dns` | number | Milliseconds looking up the host name. |
| `timings.connect` | number | Milliseconds opening the connection, with `ssl`. |
| `timings.ssl` | number | Milliseconds in the TLS handshake. `connect` includes them. |
| `timings.send` | number | Milliseconds sending the request. |
| `timings.wait` | number | Milliseconds waiting for the first byte. |
| `timings.receive` | number | Milliseconds reading the response. |
<!-- end -->

```hark,conditions
timings.blocked > 500ms
timings.dns > 200ms
timings.connect - timings.ssl > 100ms
timings.send > 1s
timings.wait > 0.8 * time
timings.receive > 0.5 * time
```

## The cache

<!-- table: cache -->
| Field | Type | What it is |
| --- | --- | --- |
| `cache.beforeRequest` | object | The cached copy before the request. |
| `cache.afterRequest` | object | The cached copy after the request. |
<!-- end -->

```hark,conditions
defined cache.beforeRequest and not defined cache.afterRequest
```

Both have the same fields. Few tools write them:

<!-- table: cache.beforeRequest -->
| Field | Type | What it is |
| --- | --- | --- |
| `cache.beforeRequest.expires` | time | When the copy expires. |
| `cache.beforeRequest.lastAccess` | time | When the copy was last used. |
| `cache.beforeRequest.eTag` | string | The copy's `ETag`. |
| `cache.beforeRequest.hitCount` | number | How often the copy was used. |
<!-- end -->

```hark,conditions
cache.beforeRequest.expires < startedDateTime
defined cache.beforeRequest.lastAccess
cache.afterRequest.eTag != cache.beforeRequest.eTag
cache.beforeRequest.hitCount > 0
```

## The page

In a rule about an entry, `page` is the page that the entry belongs to. In a rule with
`scope: page`, it is the current one.

<!-- table: page -->
| Field | Type | What it is |
| --- | --- | --- |
| `page.id` | string | What `pageref` of its entries says. |
| `page.title` | string | The title of the page. |
| `page.startedDateTime` | time | When the page began to load. |
| `page.pageTimings` | object | How long the page took to load. |
| `page.entries` | list of entries | The entries of the page. Computed by HARK. |
| `page.document` | entry | The entry that loaded the page's HTML. Computed by HARK. |
<!-- end -->

```hark,conditions
page.id == "page_1"
page.title contains "Checkout"
startedDateTime - page.startedDateTime > 10s
page.pageTimings.onLoad > 3s
count(page.entries) > 200
request.url.scheme == "http" and page.document.request.url.scheme == "https"
```

<!-- table: page.pageTimings -->
| Field | Type | What it is |
| --- | --- | --- |
| `page.pageTimings.onContentLoad` | number | Milliseconds from the page's start until its content was loaded. |
| `page.pageTimings.onLoad` | number | Milliseconds from the page's start until the page was loaded. |
<!-- end -->

```hark,conditions
page.pageTimings.onContentLoad > 1s
page.pageTimings.onLoad > 3s
```

## The file

<!-- table: log -->
| Field | Type | What it is |
| --- | --- | --- |
| `log.version` | string | The version of the HAR format. |
| `log.creator` | object | The tool that wrote the file. |
| `log.browser` | object | The browser that was recorded. |
| `log.pages` | list of pages | Every page of the file. |
| `log.entries` | list of entries | Every entry of the file. |
<!-- end -->

```hark,conditions
log.version == "1.2"
log.creator.name == "WebInspector"
log.browser.name == "Firefox"
count(log.pages) == 1
index == count(log.entries) - 1
```

<!-- table: log.creator -->
| Field | Type | What it is |
| --- | --- | --- |
| `log.creator.name` | string | The name. |
| `log.creator.version` | string | The version. |
<!-- end -->

```hark,conditions
log.creator.name == "mitmproxy" and log.creator.version startswith "11."
```

`log.browser` has the same two.

## Fields that tools add

A HAR file can have more fields, whose names begin with an underscore. Rules can use all of them,
and their type is always dynamic. These are common:

<!-- table: vendor -->
| Field | Type | What it is |
| --- | --- | --- |
| `_resourceType` | dynamic | Chrome: the type of the resource, such as `script`. |
| `_initiator` | dynamic | Chrome: what made the request, with `type`, `url`, `lineNumber` and `stack`. |
| `_priority` | dynamic | Chrome: the priority, such as `High`. |
| `_fromCache` | dynamic | Chrome: `memory` or `disk`, if it came from a cache. |
| `_connectionId` | dynamic | Chrome: the ID of the connection. |
| `_webSocketMessages` | dynamic | The WebSocket messages, each with `type`, `time`, `opcode` and `data`. |
| `response._transferSize` | dynamic | Chrome: bytes transferred. |
| `response._error` | dynamic | Chrome: why the request failed. |
| `response._fetchedViaServiceWorker` | dynamic | Chrome: whether a service worker answered. |
| `timings._blocked_queueing` | dynamic | Chrome: milliseconds spent in a queue. |
<!-- end -->

```hark,conditions
_resourceType == "script"
_initiator.type == "parser"
_priority in ["High", "VeryHigh"]
_fromCache == "disk"
defined _connectionId
for any m in _webSocketMessages : (m.type == "send" and m.data contains "password")
response._transferSize == 0
response._error contains "ERR_BLOCKED"
response._fetchedViaServiceWorker == true
timings._blocked_queueing > 1s
```

If the name has other characters, put it in brackets: `entry["_my-field"]`.
