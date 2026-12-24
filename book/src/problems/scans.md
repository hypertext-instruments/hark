# Problems during a scan

## A rule does not match, and should

HARK cannot know what you expected, so it says nothing. Check these, the most common first.

**A value is missing.** A missing value makes a test neither true nor false, and `not` does not
change that. See [Missing values](../rules/missing.md).

**The recording has no bodies.** Many tools leave them out. This rule matches the entries that
have one, so if it finds nothing, there are none:

```hark
rule has_body {
  condition:
    defined response.body
}
```

**Case.** `==`, `contains` and patterns are exact. Try `iequals`, `icontains` or `nocase`.

**The page is not known.** `isThirdParty` compares an entry with its page. If the recording has no
pages, it is missing. Compare with your own domains instead:
`not in_domain(request.url.host, "shop.example")`.

**A `global` rule is in the way.** Where it does not match, no other rule about entries runs.

To find the part that fails, take tests out of the condition until the rule matches. `jq` shows what
the entry really holds:

```sh
jq '.log.entries[5].response.headers' capture.har
```

## The recording was sanitized

Chrome can remove cookies and the `Authorization` header when it saves a HAR file. Rules about them
then find nothing. Worse, a rule about their absence matches everything:

```hark,conditions
not request.headers.has("authorization")
```

Export the file again with sensitive data, or write rules about what is there.

## Not a HAR file

```console
$ hark scan first.hark first.hark
error: first.hark: not a HAR file: expected value at line 1 column 1
```

The file has to be JSON, and to have a list at `log.entries`. HARK goes on with the other files, and
exits with 1 at the end.

## A rule reached a limit

There is a limit to the work that a rule may do on one entry, page or file. Here it is set very low,
to show what happens:

```console
$ hark scan --max-steps 2 first.hark shop.har
error: shop.har: rule `server_error` on entry 0: the rule took more steps than the limit
error: shop.har: rule `server_error` on entry 1: the rule took more steps than the limit
error: shop.har: rule `server_error` on entry 2: the rule took more steps than the limit
error: shop.har: rule `server_error` on entry 3: the rule took more steps than the limit
error: shop.har: rule `server_error` on entry 4: the rule took more steps than the limit
error: shop.har: rule `server_error` on entry 5: the rule took more steps than the limit
```

HARK does not know whether such a rule matches, and says so rather than keep silent. The other rules
are not affected. First see whether the rule does more than it needs to:

- A loop inside a loop over all `entries` is the usual cause. Use `select:` to go through fewer.
- Put the cheap tests first. `and` stops at the first one that is false.

If the file is just large, raise the limit. `hark scan --help` lists the options.

## A body cannot be decoded

A warning says so if a body should be Base64 and is not. It counts as [missing](../rules/missing.md),
and the scan goes on.
