# Introduction

HARK is a language for rules that find things in HAR files. It does for them what
[YARA](https://virustotal.github.io/yara-x/) does for binaries.

A HAR file is a recording of web traffic: every request that a browser made, and every response
it got. Browsers, proxies and test tools can all save one. HARK answers questions about such a
recording:

- Does a secret leave in a URL?
- Which cookies lack the flags that protect them?
- What made this page slow?
- Was a login guessed?

A rule states what to look for. This one finds requests that carry a JSON Web Token in their URL
to somebody else's site:

```hark
{{#include examples/token.hark}}
```

The `hark` command runs the rule on a recording, and writes one JSON object for each match. Here
`jq` spreads it over several lines:

```console
$ hark scan token.hark shop.har | jq
{
  "rule": "token_in_url",
  "scope": "entry",
  "tags": [
    "secret"
  ],
  "meta": {
    "description": "A JSON Web Token in a URL ends up in logs and browser histories",
    "severity": "high"
  },
  "entries": [
    4
  ],
  "matches": [
    {
      "pattern": "$jwt",
      "entry": 4,
      "target": "request.url",
      "offset": 44,
      "length": 50,
      "text": "sha256:c1557b4219af2de5"
    }
  ]
}
```

The rule matched entry 4, the fifth request in the file. Because of `redact`, the report has a
hash in place of the token.

[The playground](https://hypertext-instruments.github.io/hark/playground/) opens with this rule and
this recording. There you can change the rule and see at once what it matches. It runs in your
browser, and does not upload the recordings that you open.

## Where to go next

- New to HARK: try [the playground](https://hypertext-instruments.github.io/hark/playground/), or
  [install it](installation.md), then write [your first rule](first-rule.md).
- You know YARA: read [what changes from YARA](specification.md#what-changes-from-yara), then
  [Conditions](rules/conditions.md).
- A rule does not do what you expect: see [Missing values](rules/missing.md), the most common
  reason, and [Problems during a scan](problems/scans.md).
- You want to know what a rule can ask: see every [field](reference/fields.md) and
  [function](reference/functions.md).
- You need an exact answer: the [specification](specification.md) defines everything.

HARK only reads files. It never changes them, sends a request or replays traffic.
