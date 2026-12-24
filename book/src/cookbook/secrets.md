# Secrets and personal data

All patterns here have `redact`, so the report does not become another place with secrets in it.

## Known kinds of keys

Many services begin their keys with letters that are easy to find:

```hark,recipe
rule known_key : secret {
  meta:
    severity = "high"
  patterns:
    $aws = /\b(AKIA|ASIA)[A-Z0-9]{16}\b/ redact
    $github = /\bgh[pousr]_[A-Za-z0-9]{36}/ redact
    $slack = /\bxox[abprs]-[A-Za-z0-9-]{10,}/ redact
    $stripe = /\b[rs]k_live_[A-Za-z0-9]{16,}/ redact
    $private_key = /-----BEGIN ([A-Z]+ )?PRIVATE KEY-----/ redact
  condition:
    any of them
}
```

This searches the whole entry. The `target` in the report says where the key was. A key in
`response.body` is the worst: everybody who opens the page gets it.

## A secret in a URL

URLs end up in logs, in the history of the browser and at other sites. This looks at the names of
the parameters:

```hark,recipe
rule secret_in_url : secret {
  condition:
    for any name, value in request.queryString : (
      name matches /^(access_?token|api_?key|password|secret|session_?id)$/i and
      len(value) > 0
    )
}
```

To look for the secret itself, whatever its name is, see the rule in the
[introduction](../introduction.md).

## A password without HTTPS

Anyone on the same network can read what is sent over `http`:

```hark,recipe
rule password_without_https : secret {
  condition:
    request.url.scheme == "http" and
    for any p in request.body.form : (p.name icontains "password")
}
```

For a login that sends JSON, test `defined request.body.json.password` instead of the loop.

## An email address sent to others

```hark,recipe
rule email_to_others : privacy {
  patterns:
    $email = /[\w.+-]+(@|%40)[\w-]+(\.[\w-]+)+/ redact in request.url, request.body
  condition:
    $email and isThirdParty
}
```

`%40` is how an `@` is often written in a URL. Many trackers send a hash of the address, which
looks like random letters. If you know the address, let HARK compute the hash:

```hark,recipe
external string EMAIL = "ana@shop.example"

rule hashed_email_to_others : privacy {
  condition:
    isThirdParty and
    with hash = sha256(lower(EMAIL)) : (
      request.url icontains hash or request.body icontains hash
    )
}
```

Set the address with `-d EMAIL=...`.

## A token that travels

To take a token out of one answer and look for it in later requests, see
[the same value in two places](../rules/scopes.md#the-same-value-in-two-places).
