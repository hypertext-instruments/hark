# hark

HARK does for HTTP Archive (HAR) files what
[YARA](https://virustotal.github.io/yara-x/) does for binaries. A rule names some
patterns, states a condition over them, and reports every place the condition holds.

```
rule bearer_token_in_url : secret {
  meta:
    severity = "high"
  patterns:
    $jwt = /eyJ[\w-]+\.eyJ[\w-]+\.[\w-]*/ redact in request.url
  condition:
    $jwt and isThirdParty
}
```

```
hark scan rules.hark capture.har     # One JSON object per match
hark check rules.hark                # Errors and warnings in rules
hark fmt rules.hark                  # Format in place
hark lsp                             # Language server, for editors
```

To see a match, scan a capture from this repository. Its entries 1 to 4 are three failed
logins and a successful one:

```
$ hark scan rules/examples.hark conformance/level2/password_guessing/input.har
{"rule":"password_guessing","scope":"log","tags":["auth","correlation"],"meta":{},"entries":[1,2,3,4],"matches":[]}
```

`scan` exits with 0 whether or not a rule matches. It exits with 1 if the rules have an
error, a file cannot be scanned or a rule reaches a limit, and says why on standard error.
`-d NAME=VALUE` sets an external value, `--redact-all` reports hashes instead of
matched text, and `hark scan --help` lists the limits. Errors and warnings are colored in a
terminal unless `NO_COLOR` is set; `--color` overrides that.

[The book](https://hypertext-instruments.github.io/hark/) explains how to write and run rules, and
[the playground](https://hypertext-instruments.github.io/hark/playground/) runs them in your
browser, without installing anything.
[docs/spec.md](docs/spec.md) defines the language, and
[rules/examples.hark](rules/examples.hark) holds example rules. To scan from Rust, use the
`hark-rules` crate, which is imported as `hark`;
[crates/hark-rules/examples/scan.rs](crates/hark-rules/examples/scan.rs) is a complete program.

The library also works as WebAssembly, in a browser (`wasm32-unknown-unknown`) or on a
server (`wasm32-wasip1`). A browser has no files to read, so load the rules yourself and
use `Compiler::compile_with`, which asks your code for each `include`.

From JavaScript or TypeScript, use the package
[@hypertext-instruments/hark](crates/hark-wasm/README.md):

```
npm install @hypertext-instruments/hark
```

## Install

This installs the `hark` command:

```
cargo install --locked hark-cli
```

To install it from a checkout instead:

```
cargo install --locked --path crates/hark-cli
```

To use the library, run `cargo add hark-rules`. The crate named `hark` is an unrelated
project, so `cargo install hark` and `cargo add hark` do not get this one.

## Editor support

The book has the setup for
[Zed, Neovim, Helix and other editors](https://hypertext-instruments.github.io/hark/editors.html).

`hark lsp` is a language server. It shows the errors and warnings of `hark check` while you type,
completes names, describes them, and formats like `hark fmt`; see
[hark-lsp](crates/hark-lsp/README.md).
[tree-sitter-hark](https://github.com/hypertext-instruments/tree-sitter-hark) highlights and folds
rule files, and [zed-hark](https://github.com/hypertext-instruments/zed-hark) is the extension for
Zed, which uses both.

## Build

Debug build:

```
cargo build
```

Release build:

```
cargo build --release
```

Run:

```
cargo run -p hark-cli -- scan rules/examples.hark capture.har
```

Run tests:

```
cargo test
```

## Other implementations

[conformance/](conformance/README.md) has test cases for the language as plain data, so that
an implementation in any language can be checked against them.

## Contributing

See [docs/CONTRIBUTING.md](docs/CONTRIBUTING.md). The rest of `docs/`:

- [development.md](docs/development.md): environment (including Nix), layout, building,
  testing, and CI
- [code-style.md](docs/code-style.md): formatting, linting, and conventions
- [spec.md](docs/spec.md): the language
- [implementation-notes.md](docs/implementation-notes.md): choices the specification leaves
  to implementations
- [releasing.md](docs/releasing.md): cutting a release

#### License

<sup>
Licensed under <a href="LICENSE">MIT license</a>.
</sup>
