# Implementation Notes

[spec.md](spec.md) defines the language, and decides everything that affects which rules
match and what a match reports. It leaves a few things to each implementation. These are the
choices made here.

- **Steps.** A step is one expression evaluated, one kilobyte of text read, or 16 bytes of
  text written. Searching for patterns is not counted, since each search runs at most once
  per entry.
- **Loop nesting.** A rule over the limit gets a warning when it is compiled, and an error on
  every item when it runs.
- **Nesting of expressions.** At most 64 levels, counting parentheses. JSON never nests more
  than 512 levels, whatever limit the host sets. Both keep recursion within a normal
  thread's stack.
- **Errors in private rules.** An error in a `private` rule that is not `global` is reported
  through the rules that refer to it, not on its own.
- **Delivery.** `hark` writes matches to standard output, and errors and warnings to standard
  error. It exits with 1 if the rules have an error, a file could not be scanned or a rule could
  not be decided, and with 2 if the command line is wrong. Matches and warnings do not change
  the exit status.
