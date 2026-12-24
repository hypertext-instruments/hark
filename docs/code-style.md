# Code Style

`cargo fmt` and `cargo clippy` enforce much of this; review covers the rest.

## Formatting

```bash
cargo fmt --all               # Format all code
cargo fmt --all -- --check    # Check formatting without changing files
```

- Max line width: 100 characters
- Use 4 spaces for indentation
- Rust 2024 edition, format style edition 2024

## Linting

```bash
cargo clippy --all --all-features --tests -- -D warnings
```

The project has strict clippy lints enabled in `[workspace.lints]` in the
root `Cargo.toml`.

## General Rules

- No `.unwrap()` in production code (allowed in tests) - use `?` or `.ok_or_else()`
- Use `parking_lot::{Mutex, RwLock}` instead of `std::sync` equivalents. Clippy rejects
  the `std` types through `disallowed-types` in `clippy.toml`. `parking_lot` is not a
  dependency until needed: run `cargo add parking_lot` in the member that locks.
- Use `Self` instead of repeating the type name
- Inline format args: `format!("{x}")` not `format!("{}", x)`

## Imports

Default behavior of `rustfmt`. Do not change the granularity of any imports and preserve
the original structure written by the developer.

## Comments

Short sentences. RFC 2119 keywords for obligations. Comments only where code needs
clarification — never narration.

## Struct and Enum Members

When members of a `struct`, `enum`, or similar item carry doc comments, separate each
member with a blank line. The comment and the member it describes read as one unit, and
without the blank line adjacent units run together.

Undocumented members need no blank line between them.

## Error Handling

- Use `thiserror` in the libraries, and `anyhow` in `hark-cli`.
- An error in a rule file is a `Diagnostic` with a position, not an `Error`.
- Prefer `Result<T, E>` over panics
- Use `expect()` only when failure is truly impossible or during initialization
- Never use `unwrap()` in library code

## Logging

Use the `log` crate macros:

```rust
log::info!("...");
log::debug!("...");
log::warn!("...");
log::error!("...");
```

## Documentation

- Document all public APIs with `///` doc comments
- Include examples in doc comments for complex functions
- Use `//!` for module-level documentation
- Keep comments concise and up-to-date
