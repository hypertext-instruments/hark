# Pages and whole files

The rules so far look at one entry at a time. That is enough for “this request is slow”, but not
for “this page loads too much” or “a login succeeded after many failures”. For those, a rule needs
a different `scope:`.

| Scope | The condition is tested | Use it for |
| --- | --- | --- |
| `entry` | Once for each entry. This is the default. | A secret, a header, a slow request |
| `page` | Once for each page | The weight and speed of a page |
| `log` | Once for the file | What happens across requests |

## Pages

In `page` scope, `page` is the current page and `entries` are its entries:

```hark
rule heavy_page : performance {
  scope: page
  condition:
    page.pageTimings.onLoad > 3s and
    sum([e.response.content.size for e in entries]) > 5MB
}
```

There is no current entry here, so `request` alone is an error. Go through `entries`, as this
rule does, or name some of them first.

## Naming a set of entries

`select:` names the entries that pass a test. Write the test as in a rule about one entry:

```hark
rule too_many_trackers : privacy {
  scope: page
  select:
    tracker = isThirdParty and response.content.size < 100
    script = _resourceType == "script"
  condition:
    count(tracker) > 10 or count(script) > 50
}
```

A set is a list, so ask `count(tracker) > 0`, and not just `tracker`.

## One thing after another

In a file, requests have an order. `->` says that something in one set started before something in
another:

```hark
rule password_guessed : auth {
  scope: log
  select:
    failed = request.url.path endswith "/login" and response.status == 401
    success = request.url.path endswith "/login" and response.status == 200
  condition:
    failed -> failed -> failed -> success within 60s
}
```

This is true if three failed logins and then a successful one started within a minute. Other
requests may come between them.

## The same value in two places

`->` only looks at the order. To follow a value from one request to another, use a loop inside a
loop. This rule takes the token out of the answer to a login, and looks for it in later requests to
other companies:

```hark
rule token_leaves_after_login : exfil {
  scope: log
  select:
    login = request.method == "POST" and request.url.path endswith "/login"
    outbound = isThirdParty
  condition:
    for any l in login : (
      for any token in jsonpath(l.response.body, "$..access_token") : (
        for any o in outbound : (
          o.startedDateTime > l.startedDateTime and o.request.url contains token
        )
      )
    )
}
```

## Using rules about entries

From a rule about a page or the file, name the entry that you mean:

```hark
private rule failed_request {
  condition:
    response.status >= 500
}

rule many_failures {
  scope: log
  condition:
    count([e for e in entries where failed_request(e)]) >= 3
}
```

In `select:`, the name alone is enough, as in `bad = failed_request`.

## Which entries are reported

For these rules, `entries` in the [output](../cli/output.md) lists the entries that made the
condition true. For `password_guessed`, that is the three failures and the success. The list is
empty if the condition is not about particular entries, such as one that only tests
`page.pageTimings.onLoad`. The specification has [the details](../specification.md#evidence).
