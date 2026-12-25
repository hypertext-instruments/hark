# Development

## Environment

`flake.nix` provides a dev shell with the toolchain from `rust-toolchain.toml`. With
direnv, `.envrc` loads it on `cd`; without, run `nix develop`. Personal environment
variables go in `.envrc.local`, which is ignored by git.

Nix flakes only see files tracked by git: `git add` a new file before Nix commands use
it.

`rust-toolchain.toml` is the single toolchain definition. rustup and Nix both read it;
change the channel or components there.

Without Nix, install Rust with [rustup](https://rustup.rs). It reads `rust-toolchain.toml`
and installs the same toolchain and components on first use.

## Project Layout

```
hark/
├── Cargo.toml           # Workspace root: shared metadata, dependencies, lints, profiles
├── book/                # The guide for users, built with mdBook
├── conformance/         # Test cases as plain data, for any implementation
├── crates/
│   ├── hark-syntax/     # Rule text to syntax tree: lexer, parser, diagnostics, formatter
│   ├── hark-har/        # HAR loading: JSON, bodies, URLs, times, and the table of fields
│   ├── hark-compiler/   # Syntax tree to program: names, types, patterns, includes
│   ├── hark-engine/     # Runs a program on a HAR file: values, search, evidence, limits
│   ├── hark-rules/      # The public library, `hark`, and the tests of the whole language
│   ├── hark-lsp/        # The language server, which `hark lsp` runs
│   ├── hark-cli/        # The `hark` binary: scan, check, fmt, lsp
│   └── hark-wasm/       # The JavaScript package, for browsers and Node
├── docs/
├── playground/          # The website that runs rules in the browser
├── rules/               # The example rules of the specification
└── scripts/             # Helpers that Cargo and CI call
```

A Cargo workspace. Its members sit in `crates/`, each in a folder named after its package.
A new crate MUST be added to `workspace.members` in the root `Cargo.toml`; there is no glob.

Dependencies go one way:

```
hark-syntax ──┬── hark-compiler ── hark-engine ── hark-rules ──┬── hark-lsp ── hark-cli
hark-har ─────┘                                                ├── hark-cli
                                                               └── hark-wasm
```

[spec.md](spec.md) defines the language. [implementation-notes.md](implementation-notes.md)
lists the choices it leaves to each implementation. A change to the code that alters a result
MUST come with a change to the specification.

### Workspace Rules

- Logic belongs in the libraries. `hark-cli` stays thin: argument parsing, logging setup,
  and output. `hark-wasm` only turns values into JavaScript's and back, and `hark-lsp` into the
  protocol's. Of the libraries, these three depend on `hark-rules` alone, except that `hark-cli`
  also runs `hark-lsp`.
- `hark-rules` is the stable interface. It re-exports what a host needs, and the other
  crates MAY change at any time. Its library is named `hark`, so code says `use hark::...`.
  The package cannot be: `hark` on crates.io is an unrelated crate.
- `crates/hark-har/src/schema.rs` is the one table of HAR fields. The compiler checks names and
  types against it and the engine reads by it, so a new field is added only there. It also has the
  descriptions that editors show, as `crates/hark-compiler/src/builtins.rs` has for functions and
  `crates/hark-syntax/src/words.rs` for reserved words.
- Shared metadata lives in `[workspace.package]`. Members MUST inherit it with
  `version.workspace = true`, `edition.workspace = true`, and so on. Only `name`,
  `description` and `readme` are set per crate, and what has to differ: the category of
  `hark-cli` and `hark-lsp`, and `publish` in `hark-wasm`, which goes to npm.
- Each crate has its own `README.md`, which crates.io shows, and a link to `LICENSE`. Links in
  that README MUST be full URLs.
- Lints live in `[workspace.lints]`. Every member MUST opt in with:

  ```toml
  [lints]
  workspace = true
  ```

- Dependencies shared by more than one member SHOULD be declared in
  `[workspace.dependencies]` and referenced with `dep.workspace = true`.
- Members are declared there with their path and version, so a member that uses
  `hark-har` adds `hark-har.workspace = true`.

## Build and Run

```bash
cargo build                 # Build (debug)
cargo build --release       # Build (release, optimized)
cargo check --workspace     # Check without building
cargo doc --open            # Build and open the API docs

# Run the binary
cargo run -p hark-cli -- scan rules/examples.hark capture.har

# Run with info-level logging
RUST_LOG=info cargo run -p hark-cli -- scan rules/examples.hark capture.har
```

Logging goes to stderr through `env_logger`, initialized at the top of `main`. Only
errors print by default; `RUST_LOG` raises the level (`debug`, `info`, ...) or filters by
module (`RUST_LOG=hark=debug`).

Nix builds the binary from a clean copy of the sources:

```bash
nix build                   # Build the binary into ./result
nix run                     # Build and run it
```

`nix build` reads `Cargo.lock`. Commit it, and run `cargo build` once first in a new
checkout that lacks it.

## Testing

```bash
cargo test                    # Run all tests, every member
cargo test test_name          # Run a single test by name
cargo test module_name::      # Run tests in a specific module
cargo test -- --nocapture     # Run tests with output
cargo test --lib              # Run only unit tests (no integration tests)
cargo test --doc              # Run only doc-comment examples

# Run tests for a single crate
cargo test -p hark-engine
```

The libraries, except `hark-lsp`, also run as WebAssembly. This runs their tests under Node:

```bash
cargo test --workspace --exclude hark-cli --exclude hark-lsp --exclude hark-wasm \
  --lib --tests --target wasm32-wasip1
```

They MUST NOT need threads, a clock, or a file system. `Compiler::compile_file` and
`compile_str` read files; `compile_with` is their equivalent without one.

`hark-wasm` is the JavaScript package, `@hypertext-instruments/hark` on npm. Its tests are
in JavaScript and use the built package, so build it first, with
[wasm-pack](https://wasm-bindgen.github.io/wasm-pack/):

```bash
# Build into crates/hark-wasm/pkg
scripts/npm-package.sh

node --test crates/hark-wasm/tests/package.test.mjs
```

A change to what rules mean SHOULD come with a case in `conformance/`; see its
[README](../conformance/README.md). `crates/hark-rules/tests/robustness.rs` runs altered rules and
files, and `crates/hark-rules/tests/limits.rs` reaches every limit.

## The Book

`book/` is the guide for people who write rules, built with
[mdBook](https://rust-lang.github.io/mdBook/). `nix develop` has it, and without Nix,
`cargo install mdbook --version 0.5.4 --locked` installs it.

```bash
mdbook serve book --open        # Read it while you edit
cargo test -p hark-cli --test book
```

The test checks the examples, so the book cannot fall behind the code. The language of a code
block says how; see the top of `crates/hark-cli/tests/book.rs`. An example that is a `text` or `sh`
block is not checked, so use those only for what cannot be. A recipe in the cookbook also needs an
entry that it matches in `book/src/examples/cookbook.har`, with its name in the `comment`.

The examples in `book/src/embedding/` are tested elsewhere: those in Rust as documentation tests of
`hark-rules`, and those in JavaScript with the tests of `hark-wasm`.

The tables of fields and functions in `book/src/reference/` are generated from the code, and a test
fails if they are out of date. After a change to a field or a function, write them again, and add a
condition that uses what is new below its table:

```bash
UPDATE_BOOK=1 cargo test -p hark-rules --test reference
```

`book/theme/hark.js` highlights the rules, and needs each new reserved word.

The book explains, and [spec.md](spec.md) decides. The book includes the specification, so its
links MUST be full URLs. A change that a user can see SHOULD come with a change to the book.

`.github/workflows/book.yml` publishes it at <https://hypertext-instruments.github.io/hark/> with
each release. To publish a fix in between, run that workflow from the Actions tab.

## The Playground

`playground/` is the page at <https://hypertext-instruments.github.io/hark/playground/>, which is
published with the book. It is written in TypeScript with [Solid](https://www.solidjs.com) and
[Tailwind CSS](https://tailwindcss.com), and built with [Vite](https://vite.dev). It uses the
JavaScript package from this checkout, so build that first:

```bash
scripts/npm-package.sh
cd playground
npm ci --ignore-scripts
npm run dev                     # Open it, and see each change at once
npm test
npm run check                   # Types, oxlint and the format of oxfmt (must pass)
npm run lint:fix                # Fix what oxlint can
npm run format:fix              # Format the code
```

- `src/components/` draws the page, `src/stores/` holds its state, and `src/lib/` does the rest.
  Modules in `src/lib/` do not use Solid.
- `src/lib/har.ts` prepares a recording for display, and MUST count bytes as the engine does. A test
  compares the two.
- `src/lib/language.ts` colors the rules. A test fails if a reserved word is missing.
- HARK runs in two workers. One checks rules and answers the page, and the other scans, so that a
  scan can be stopped.
- A recording MUST NOT leave the page: not to a server, not into a link, not into the storage of
  the browser. The content security policy in `index.html` blocks all other websites.
- Text from rules and recordings MUST NOT become HTML. A test fails if the source has `innerHTML`.
- Colors are tokens in `src/styles/globals.css`. Corners are square, and `data-hint` takes the place
  of tooltips: the status bar shows it. A test checks this, and that text has enough contrast.

`scripts/website.sh` builds the book and the playground together, as they are published.

## Continuous Integration

`.github/workflows/ci.yml` runs on every push to `main` and every pull request. Its
actions are pinned to commits; Dependabot keeps the pins current.

- **Detect code changes**: diffs the change against its base. When every changed file is
  one that cannot affect the build (Markdown, `docs/`, `LICENSE`, the issue templates,
  `.github/release.yml`), the jobs below are skipped. `book/` and `docs/spec.md` do not count
  as such, because the tests read them.
- **check**: formatting, clippy, tests, and `cargo doc` with warnings denied
- **msrv**: `cargo check` with the oldest Rust allowed by `rust-version` in the root
  `Cargo.toml`
- **wasm**: runs the libraries' tests on `wasm32-wasip1`, then builds and tests the
  JavaScript package
- **book**: builds the book and the playground, and tests and checks the playground
- **deny**: `cargo deny check` against `deny.toml` (licenses, advisories, sources)
- **CI passed**: fails if any job above failed. It is the check `main` requires before a
  pull request merges; see [CONTRIBUTING.md](CONTRIBUTING.md#repository-settings).

A file type that can affect the build MUST NOT be added to the list in **Detect code
changes**. A Markdown file that becomes code, such as a README included as crate docs with
`#![doc = include_str!(...)]`, MUST be taken off it.

A weekly scheduled run checks everything and adds **latest-deps**, which runs
`cargo update` before testing to catch breakage from new dependency releases that
`Cargo.lock` hides. It is not part of **CI passed**. Dependabot opens
weekly update PRs for Cargo and GitHub Actions.

Raising `rust-version` is a deliberate change: dependencies that need a newer Rust fail
the **msrv** job until it is raised. A new dependency license that `deny.toml` does not
allow fails **deny**; add it to `licenses.allow` only after checking it.
