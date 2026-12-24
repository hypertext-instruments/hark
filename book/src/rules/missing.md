# Missing values

Recordings are often incomplete. A tool may leave out bodies, a response may lack a header, and a
cookie may not say whether it is secure. If a rule asks for something that is not there, the
value is `undefined`.

This is not an error. A test on a value that is `undefined` is `undefined` too, and a
condition that ends up `undefined` does not match. Most rules need no care about it:

```hark,conditions
response.headers["server"] contains "nginx"
```

If there is no `server` header, this does not match.

## Beware of `not`

`not undefined` is still `undefined`, so this rule is silent about the cookies it was written to
find:

```hark
rule insecure_cookie_wrong {
  condition:
    for any c in response.cookies : (not c.secure)
}
```

`secure` is optional in HAR, and most tools leave it out if the cookie is not secure. Then
`c.secure` is `undefined`, and so is `not c.secure`.

Say what a missing value should count as, with `??`:

```hark
rule insecure_cookie {
  condition:
    for any c in response.cookies : (not (c.secure ?? false))
}
```

`a ?? b` is `a` if it has a value, and otherwise `b`.

The same goes for `!=`. This does not match a response without the header:

```hark,conditions
response.headers["x-frame-options"] != "DENY"
```

This does:

```hark,conditions
(response.headers["x-frame-options"] ?? "") != "DENY"
```

## Is it there?

`defined` is always true or false:

```hark,conditions
defined response.body
not defined request.headers["authorization"]
```

For headers, cookies and parameters, `.has("name")` says the same.

## How it combines

| Expression | Result |
| --- | --- |
| `undefined and X` | `false` |
| `undefined or X` | `X` |
| `not undefined` | `undefined` |
| `undefined == X`, `undefined != X`, `undefined < X` | `undefined` |
| `undefined ?? X` | `X` |
| `defined undefined` | `false` |

So one missing value does not spoil an `or`: the other side still counts.

## What else is `undefined`

- A size or time of `-1`, which is how HAR says “not known”. `timings.dns < 5` is therefore not
  true of a request that needed no DNS lookup.
- `null`.
- A body that is not JSON, if you ask for its `.json`.
- The result of a function that cannot do its work, such as `jwt("hello")`.

A pattern is different. It is found or it is not, so `not $a` is true if there is nothing to
search.
