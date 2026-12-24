# Loops and lists

An entry has many headers, cookies and parameters. A loop tests them one by one:

```hark
rule session_cookie_without_httponly : cookie {
  condition:
    for any c in response.cookies : (
      c.name icontains "session" and not (c.httpOnly ?? false)
    )
}
```

`c` is a name of your choice for the current item. Its fields depend on the list. A header has
`.name` and `.value`, and a cookie also has fields such as `.domain`, `.secure` and `.expires`.

## How many

| Loop | True if the test is true for |
| --- | --- |
| `for any` | At least one item |
| `for all` | Every item |
| `for none` | No item |
| `for 3` | At least three |
| `for 50%` | At least half |

`for all` is false for an empty list, so that “every cookie is insecure” is not said of a response
without cookies.

## Names and values

With two variables, a loop over headers, cookies or parameters gives the name and the value. For a
list, these are the position and the item. For a JSON object, they are the key and the value:

```hark,conditions
for any name, value in request.queryString : (name icontains "token" and len(value) > 20)
for any key, value in response.body.json : (key == "debug" and value == true)
```

## Numbers

```hark,conditions
for any i in (0..2) : (request.url.segments[i] == "admin")
```

## Building a list

Brackets make a new list from another. `where` chooses the items, and the part before `for` says
what to take from each:

```hark,conditions
count([c.name for c in response.cookies where c.name startswith "_"]) > 3
"admin" in [lower(s) for s in request.url.segments]
```

Use it with `sum`, `max`, `count`, `distinct` and other functions. Often the list is one of
entries, as on [the next page](scopes.md).

## Patterns

A loop can also go through patterns. Inside, `#`, `@` and `!` are about the current one:

```hark
rule repeated_secrets {
  patterns:
    $key = /key=\w+/
    $token = /token=\w+/
  condition:
    for any of them : (# in request.url > 1)
}
```
