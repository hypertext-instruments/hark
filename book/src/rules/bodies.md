# Bodies and tokens

`request.body` and `response.body` are the contents of the request and the response. HARK
decodes them, so it does not matter that a HAR file stores images as Base64.

Many recordings have no bodies. The body is [missing](missing.md) then, and rules about it do not
match.

## Text

A body works like any text:

```hark,conditions
response.body contains "stack trace"
response.body matches /<form[^>]+action="http:/i
len(response.body) == 0
```

## JSON

`.json` reads the body as JSON. Follow the names from there, with `[0]` for an item of a list, and
`["..."]` for a name that is not a plain word:

```hark,conditions
response.body.json.user.role == "admin"
response.body.json.items[0]["user-id"] == 42
count(response.body.json.items) > 100
```

If you do not know where a value is, `jsonpath` searches for it. It takes a
[JSONPath](https://www.rfc-editor.org/rfc/rfc9535) query and gives a list:

```hark,conditions
count(jsonpath(response.body, "$..password")) > 0
```

## Forms

`.form` reads a submitted form, and works like the parameters of a URL:

```hark,conditions
request.body.form["grant_type"] == "password"
request.body.form.has("card_number")
```

## JSON Web Tokens

`jwt` finds the first token in a text and decodes it. The header and the claims are JSON:

```hark,conditions
jwt(request.headers["authorization"]).header.alg iequals "none"
jwt(request.headers["authorization"]).payload.exp - startedDateTime.epoch \ 1000 > 86400
```

The second line finds tokens that are valid for more than a day. `exp` is in seconds, and `.epoch`
is in milliseconds. HARK does not verify the signature.

## A part of a text

`extract` takes a text, a regular expression and the number of a group in it. Group 0 is all that
matched:

```hark,conditions
extract(response.body, /"version":"(\d+)\./, 1) == "2"
```

## Naming a value

`with` gives a value a name, so that you write it once:

```hark
rule token_never_expires : auth {
  condition:
    with token = jwt(request.headers["authorization"]) : (
      defined token.payload.sub and not defined token.payload.exp
    )
}
```

## WebSocket messages

`_webSocketMessages` is a list with the messages of a connection. The next page explains the loop:

```hark
rule password_over_websocket {
  condition:
    for any m in _webSocketMessages : (
      m.type == "send" and defined json(m.data).password
    )
}
```
