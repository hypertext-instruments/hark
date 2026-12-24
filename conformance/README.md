# Conformance suite

Test cases for the HARK language, as plain data. Any implementation of
[the specification](../docs/spec.md) can run them. This repository runs them from
`crates/hark-rules/tests/conformance.rs`.

Each case is a directory:

- `level1/<case>/` and `level2/<case>/` hold `rule.hark`, `input.har` and
  `expected.jsonl`. Scanning the HAR file with the rule file MUST give the matches in
  `expected.jsonl`: one JSON object per line, in that order. The order of the members of an
  object, and whitespace, do not count.
- `errors/<case>/` holds `rule.hark` and `expected.txt`. Compiling the rule file MUST give
  the diagnostics in `expected.txt`, one per line as `error LINE:COLUMN` or
  `warning LINE:COLUMN`, in source order. The wording of messages is not specified.

The directory names the conformance level a case needs. In cases that test many conditions
at once, a rule's name starts with `yes_` if it matches and `no_` if it does not.

Expected results come from the specification, never from what an implementation printed. A
result that the specification does not settle MUST NOT be in a case: settle it there first.
