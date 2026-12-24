# Reading the output

`hark scan` writes one line for each match, and each line is one JSON object. Errors and warnings
go to standard error, so they never mix with the matches.

[`jq`](https://jqlang.org) makes the lines easier to read:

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

| Field | Contents |
| --- | --- |
| `file` | The HAR file, if you scan more than one |
| `rule` | The name of the rule |
| `scope` | What it matched: an `entry`, a `page`, or the whole `log` |
| `tags`, `meta` | Copied from the rule |
| `entries` | The number of the matching entry, from 0 |
| `page` | The `id` of the page, for a rule with `scope: page` |
| `matches` | What the patterns found |

For a rule about a page or the whole file, `entries` lists the entries that made the condition
true. See [Pages and whole files](../rules/scopes.md#which-entries-are-reported).

## Pattern matches

`matches` has one object for each place where a pattern was found. It is empty if the rule has no
patterns.

| Field | Contents |
| --- | --- |
| `pattern` | The name of the pattern |
| `entry` | The entry it was found in |
| `target` | Where in the entry, such as `request.url` or `response.headers[2]` |
| `offset`, `length` | The position there, in bytes |
| `text` | The text, or its hash if the pattern has `redact` |
| `textEncoding` | `base64` if the match is not valid UTF-8, and `text` is therefore Base64 |

Positions in a body count bytes of the decoded body, not of the HAR file.

## The order

Matches on entries come first, in the order of the entries. Then come those on pages, then those
on the whole file. For the same entry, they are in the order of the rules.

## Working with the results

Count the matches of each rule:

```sh
hark scan rules.hark capture.har | jq -r .rule | sort | uniq -c
```

Show only what is severe, if your rules have a `severity` in their `meta`:

```sh
hark scan rules.hark capture.har | jq -c 'select(.meta.severity == "high")'
```

Look at the entry that matched:

```sh
jq '.log.entries[4].request.url' capture.har
```
