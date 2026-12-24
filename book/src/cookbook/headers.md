# Cookies and headers

## A session cookie without protection

`Secure` keeps a cookie off unencrypted connections, and `HttpOnly` hides it from scripts:

```hark,recipe
rule session_cookie_unprotected : cookie {
  condition:
    for any c in response.cookies : (
      c.name matches /sess|auth|token|(^|[._-])sid$/i and
      not ((c.secure ?? false) and (c.httpOnly ?? false))
    )
}
```

Without `?? false`, the rule would miss most of these cookies.
[Missing values](../rules/missing.md#beware-of-not) explains why.

## Missing security headers

```hark,recipe
const NEEDED = [
  "content-security-policy",
  "strict-transport-security",
  "x-content-type-options"
]

rule missing_security_header : hardening {
  condition:
    response.status == 200 and
    response.mime == "text/html" and
    not isThirdParty and
    for any name in NEEDED : (not response.headers.has(name))
}
```

The report does not say which header is missing. If you need that, write a rule for each.

## Any site may read the answer

With these two headers, a server lets any site read answers that are meant for a user who is logged
in. It repeats the `Origin` of the request, whatever that is:

```hark,recipe
rule any_origin_allowed : cors {
  condition:
    response.headers["access-control-allow-credentials"] == "true" and
    response.headers["access-control-allow-origin"] == request.headers["origin"] and
    url(request.headers["origin"]).site != request.url.site
}
```

The last line leaves out the site itself. A server may also have a list of sites that it trusts, so
try the request again with a made-up `Origin`.

## A session in a shared cache

An answer that sets a cookie is for one person. If it may be stored for everybody, another person
can get that session:

```hark,recipe
rule session_in_shared_cache : cookie {
  condition:
    response.headers["cache-control"] matches /\bpublic\b|s-maxage=[1-9]/i and
    response.headers.has("set-cookie")
}
```

## An insecure request on a secure page

```hark,recipe
rule insecure_request : hardening {
  condition:
    request.url.scheme == "http" and
    page.document.request.url.scheme == "https"
}
```

`page.document` is the entry with the HTML of the page.

## Software that tells its version

```hark,recipe
rule version_shown : hardening {
  condition:
    for any name in ["server", "x-powered-by"] : (response.headers[name] matches /\d+\.\d+/)
}
```
