# hark-cli

The `hark` command, which matches HARK rules against HTTP Archive (HAR) files.

```
cargo install --locked hark-cli
```

The `hark` crate is an unrelated project, so `cargo install hark` does not get this one.

```
hark scan rules.hark capture.har     # One JSON object per match
hark check rules.hark                # Errors and warnings in rules
hark fmt rules.hark                  # Format in place
hark lsp                             # Language server, for editors
```

A rule names some patterns and states a condition over them:

```
rule bearer_token_in_url : secret {
  patterns:
    $jwt = /eyJ[\w-]+\.eyJ[\w-]+\.[\w-]*/ redact in request.url
  condition:
    $jwt and isThirdParty
}
```

HAR files often hold live credentials, and so can the matched text in a report. Patterns
marked `redact`, or all of them with `--redact-all`, are reported as hashes.

- [The language](https://github.com/hypertext-instruments/hark/blob/main/docs/spec.md)
- [Example rules](https://github.com/hypertext-instruments/hark/blob/main/rules/examples.hark)
- [hark-lsp](https://crates.io/crates/hark-lsp), to set up an editor
- [hark-rules](https://crates.io/crates/hark-rules), to scan from Rust
