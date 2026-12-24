# Errors and APIs

## Any failed request

```hark,recipe
rule failed_request : error {
  condition:
    response.status >= 400 or response.status == 0
}
```

A status of 0 means that there was no answer. The request was blocked or cancelled, or the
connection was lost.

## An error that says it is fine

Some APIs, such as those that use GraphQL, answer 200 and put the error in the body:

```hark,recipe
rule error_with_status_200 : error api {
  condition:
    response.status == 200 and
    (count(response.body.json.errors) > 0 or defined response.body.json.error)
}
```

## JSON that is not JSON

```hark,recipe
rule broken_json : error api {
  condition:
    response.mime == "application/json" and
    len(response.body) > 0 and
    not defined response.body.json
}
```

## Details that should stay on the server

An error page with a stack trace or a database error helps an attacker:

```hark,recipe
rule error_details_shown : error {
  patterns:
    $java = /\bat [\w.$]+\([\w$]+\.java:\d+\)/ in response.body
    $python = "Traceback (most recent call last)" in response.body
    $php = /\bin \/[\w\/.-]+\.php(:| on line )\d+/ in response.body
    $sql = "You have an error in your SQL syntax" in response.body
  condition:
    any of them
}
```

## Asking again too soon

A server that answers 429 wants fewer requests. This finds a program that asks the same host again
within a second:

```hark,recipe
rule asked_again_too_soon : api {
  scope: log
  select:
    limited = response.status == 429
  condition:
    for any l in limited : (
      for any e in entries : (
        e.request.url.host == l.request.url.host and
        e.startedDateTime - l.endedDateTime in (0..1s)
      )
    )
}
```

## A call that needs many calls

A page that asks for a list, and then for each item on its own, is slow and easy to improve. The
numbers in the paths are cut out, so that `/orders/1` and `/orders/2` count as the same:

```hark,recipe
rule many_similar_calls : api performance {
  scope: page
  select:
    call = response.mime == "application/json"
  condition:
    for any start in distinct([extract(c.request.url, /^(.*\/)\d+$/, 1) for c in call]) : (
      count([c for c in call where extract(c.request.url, /^(.*\/)\d+$/, 1) == start]) >= 5
    )
}
```
