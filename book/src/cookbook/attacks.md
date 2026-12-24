# Attacks and logins

Use these on recordings of your own site, or of one that you may test. HARK sends nothing. It only
reads what was recorded.

## Many failed logins

Many wrong passwords for one name, or one wrong password for many names:

```hark,recipe
private rule failed_login {
  condition:
    request.method == "POST" and
    request.url.path endswith "/login" and
    response.status in [401, 403]
}

rule many_failed_logins : auth {
  scope: log
  select:
    failed = failed_login
  condition:
    count(failed) >= 10
}

rule many_names_tried : auth {
  scope: log
  select:
    failed = failed_login
  condition:
    count(distinct([f.request.body.form["user"] for f in failed])) >= 5
}
```

Change `"/login"` and `"user"` to what your site uses. If it answers 200 to a wrong password, look
at the body instead: `response.body contains "wrong password"`.

To find a login that worked after failures, see
[one thing after another](../rules/scopes.md#one-thing-after-another).

## Reading files from the server

A request with `../` tries to leave the folder of the site. It is normal to see attempts. What
matters is whether one worked, so this also looks for the contents of `/etc/passwd` in the answer:

```hark,recipe
rule file_read_from_server : attack {
  meta:
    severity = "high"
  patterns:
    $path = "../" urlenc in request.url, request.body
    $file = /root:[^:\n]*:0:0:/ in response.body
  condition:
    all of them
}
```

`urlenc` also finds `..%2F`, `%2e%2e/` and other ways to write the same.

## Input that comes back as HTML

If a page repeats a parameter as it is, a link can put a script on that page:

```hark,recipe
rule input_comes_back : attack {
  condition:
    response.mime == "text/html" and
    for any name, value in request.queryString : (
      with text = urldecode(value) : (
        text matches /<\w/ and response.body contains text
      )
    )
}
```

It finds only what somebody tried while recording. Type something like `<b>test` into the forms of
the site, and then scan.

## An open redirect

A parameter decides where the browser goes next, even if that is another site:

```hark,recipe
rule open_redirect : attack {
  condition:
    response.status in (300..399) and
    response.redirectURL.site != request.url.site and
    for any name, value in request.queryString : (
      with target = urldecode(value) : (
        target matches /^(https?:)?\/\// and response.redirectURL startswith target
      )
    )
}
```

Logging in through another company does this on purpose. Leave those addresses out if they are in
the way.

## A token without a signature

```hark,recipe
rule unsigned_token : auth {
  condition:
    with token = jwt(request.headers["authorization"]) : (
      token.header.alg iequals "none" or token.signature == ""
    ) and
    response.status == 200
}
```

A server that answers 200 to such a token accepts whatever is in it. Every token would do.
