# Checking and formatting

## `hark check`

`hark check` reports the errors and warnings in rule files, without a HAR file:

```sh
hark check rules.hark more-rules.hark
```

If all is well, it prints nothing. [Errors](../problems/errors.md) and
[Warnings](../problems/warnings.md) explain what it can say. It exits with 1 if there is an
error, and with 0 if there are only warnings.

Files that others include are checked with them. Check the file that includes them, since they may
use names that are defined there.

## `hark fmt`

`hark fmt` gives rule files the standard layout. It changes the files:

```sh
hark fmt rules.hark
```

It leaves a file with a syntax error alone. With `-`, it reads standard input and writes to
standard output.

## In continuous integration

These two fail if a rule file has an error or is not formatted:

```sh
hark check rules/*.hark
hark fmt --check rules/*.hark
```
