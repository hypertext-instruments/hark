# Your first rule

This page goes from a recording to a working rule. It uses [shop.har](examples/shop.har), a small
recording of a made-up shop. Download it to follow along, or use
[the playground](https://hypertext-instruments.github.io/hark/playground/), which has it already.

## Get a recording

To record your own traffic, open the developer tools of your browser, choose the Network tab,
load a page, and export the list of requests as HAR.

> **A HAR file can hold passwords, cookies and tokens.** Treat it like a password. Chrome removes
> some of these by default, which also hides them from your rules. See
> [Problems during a scan](problems/scans.md#the-recording-was-sanitized).

## Write the rule

Save this as `first.hark`:

```hark
{{#include examples/first.hark}}
```

A rule has a name and a condition. The condition is tested on every **entry** of the recording,
which is one request with its response. Where it is true, the rule matches.

`response.status` is a field of the entry. HARK uses the names that the HAR format uses, so
what you see in the file is what you write in a rule.

## Run it

```console
$ hark scan first.hark shop.har
{"rule":"server_error","scope":"entry","tags":[],"meta":{},"entries":[5],"matches":[]}
```

There is one match, on entry 5. Entries count from 0, so this is the sixth request.

## Make it more precise

Say that only the servers of the shop matter, and only answers that took long. Join the tests
with `and`:

```hark
rule slow_server_error : performance {
  meta:
    description = "A server of ours failed after a long wait"
  condition:
    response.status >= 500 and
    timings.wait > 2s and
    in_domain(request.url.host, "shop.example")
}
```

- `performance` is a tag. Tags and `meta` do not affect what matches. They are copied to the
  report, to sort and explain the results.
- `2s` is two seconds. Times are in milliseconds, so `2000` means the same.
- `in_domain` accepts `shop.example` and everything under it, such as `api.shop.example`.

## Look for text

To search for text, give it a name under `patterns` and use the name in the condition:

```hark
rule password_in_body {
  patterns:
    $password = "password=" in request.body
  condition:
    $password
}
```

`in request.body` says where to search. Without it, a pattern searches the whole entry: the URL,
all headers and both bodies.

Next, see [Scanning](cli/scan.md) for more about the command, or go straight to
[The parts of a rule](rules/parts.md).
