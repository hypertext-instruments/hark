# Scanning

`hark scan` takes a rule file, then one or more HAR files:

```sh
hark scan rules.hark capture.har
hark scan rules.hark monday.har tuesday.har
```

The examples on this page use [shop.hark](../examples/shop.hark) and
[shop.har](../examples/shop.har).

## Several HAR files

With more than one, each match says which `file` it is in. A `-` stands for standard input:

```sh
xz -dc capture.har.xz | hark scan rules.hark -
```

If a file cannot be read, HARK reports that and goes on with the others.

## Several rule files

There is one rule file on the command line. To run more, write a file that includes them:

```text
include "secrets.hark"
include "performance.hark"
```

## Setting values

A rule file can leave a value open, for you to set when you scan. `shop.hark` has this one:

```text
external list OWN_DOMAINS = ["shop.example"]
```

Set it with `-d`, or `--define`:

```sh
hark scan -d OWN_DOMAINS=shop.example,example.net shop.hark shop.har
```

| Type | Example |
| --- | --- |
| `string` | `-d NAME=text` |
| `number` | `-d NAME=250` |
| `bool` | `-d NAME=true` |
| `list` | `-d NAME=a,b,c`, or as JSON: `-d 'NAME=["a", 2]'` |

Without `-d`, the value is the one in the file. If there is none there either, it is
[missing](../rules/missing.md).

## Hiding secrets

A pattern with `redact` reports a hash in place of the text it found. To do that for every
pattern, whatever the rules say:

```sh
hark scan --redact-all rules.hark capture.har
```

The same text always gives the same hash, so reports can still be compared. A short or guessable
value can be found out from its hash, though, so do not publish such a report.

## Exit status

| Status | Meaning |
| --- | --- |
| 0 | The scan is complete, whether or not a rule matched |
| 1 | The rules have an error, a file could not be scanned, or a rule reached a limit |
| 2 | The command line is wrong |

A match is not a failure. To make a script fail when a rule matches, test whether there is any
output:

```sh
matches=$(hark scan rules.hark capture.har) || exit 1
test -z "$matches"
```

## Limits

Rules cannot run forever, or use all memory. A rule that reaches a limit is reported as an error,
never as “no match”. The limits are high enough for normal files. `hark scan --help` lists the
options to change them, and [Problems during a scan](../problems/scans.md#a-rule-reached-a-limit)
has an example.

## Colors

Errors and warnings have colors in a terminal. Turn them off with `--color never`, or by setting
`NO_COLOR`. Matches are never colored, so they are always valid JSON.
