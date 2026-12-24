# Slow pages

Record with an empty cache. Files that the browser already has take no time, and make the page look
faster than it is for a new visitor. Change the numbers to what you expect from your site.

## A slow server

`timings.wait` is the time until the first byte of the answer, which is mostly the work of the
server. `time` also has the download:

```hark,recipe
external number SLOW = 1s

rule slow_server : performance {
  condition:
    timings.wait > SLOW
}
```

For another limit, scan with `-d SLOW=500`, in milliseconds.

## A large image

```hark,recipe
rule large_image : performance {
  condition:
    response.mime startswith "image/" and response.content.size > 500KB
}
```

## Text that is not compressed

```hark,recipe
const TEXT = [
  "application/javascript",
  "application/json",
  "image/svg+xml",
  "text/css",
  "text/html",
  "text/javascript"
]

rule not_compressed : performance {
  condition:
    response.mime in TEXT and
    response.content.size > 10KB and
    not response.headers.has("content-encoding")
}
```

## A file that is loaded again on every visit

Images, styles and scripts rarely change, so the browser should keep them:

```hark,recipe
rule not_cached : performance {
  condition:
    request.url.ext in ["css", "jpg", "js", "png", "svg", "webp", "woff2"] and
    response.status == 200 and
    not isThirdParty and
    (response.headers["cache-control"] ?? "no-store") matches /no-store|no-cache|max-age=0\b/i
}
```

`?? "no-store"` makes the rule treat a missing header like one that forbids caching.

## A script that is loaded twice

```hark,recipe
rule script_loaded_twice : performance {
  scope: page
  select:
    script = request.url.ext == "js"
  condition:
    for any url in distinct([s.request.url for s in script]) : (
      count([s for s in script where s.request.url == url]) > 1
    )
}
```

The `entries` in the report are the requests for the first such script.

## Too much JavaScript

```hark,recipe
rule too_much_javascript : performance {
  scope: page
  condition:
    sum([
      e.response.content.size for e in entries where e.response.mime endswith "/javascript"
    ]) > 1MB
}
```

`endswith` covers `text/javascript` and `application/javascript`. The same rule with `"image/"` and
`startswith` adds up the images.

## A slow page

```hark,recipe
rule slow_page : performance {
  scope: page
  condition:
    page.pageTimings.onLoad > 3s
}
```
