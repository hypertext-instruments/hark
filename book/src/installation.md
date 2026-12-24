# Installation

## With Cargo

If you have [Rust](https://rustup.rs), this installs the `hark` command:

```sh
cargo install --locked hark-cli
```

The package is `hark-cli`. The one named `hark` is an unrelated project.

## Without Rust

Download the archive for your system from the
[latest release](https://github.com/hypertext-instruments/hark/releases/latest). There is one for
Linux, for macOS on Apple silicon, and for Windows. Unpack it, and put `hark` in a folder that is
on your `PATH`.

The programs are not signed, so macOS may refuse to run a downloaded one. This allows it:

```sh
xattr -d com.apple.quarantine hark
```

## From source

This builds the newest code, which may have changes that are not released yet. It needs
[Git](https://git-scm.com) and [Rust](https://rustup.rs):

```sh
git clone https://github.com/hypertext-instruments/hark
cd hark
cargo install --locked --path crates/hark-cli
```

To update it later, run `git pull` in that folder and then the last command again.

With [Nix](https://nixos.org) and its flakes turned on, you do not need Rust: `nix build` in the
same folder puts the program at `result/bin/hark`.

To build a released version instead, run `git checkout v0.3.0` first, with the version that you
want.

## Check that it works

```sh
hark --version
```

## Your editor

Editors can show errors while you type, complete names and explain them:

- **Zed:** install the [zed-hark](https://github.com/hypertext-instruments/zed-hark) extension.
- **Neovim and Helix:** follow
  [tree-sitter-hark](https://github.com/hypertext-instruments/tree-sitter-hark) for highlighting
  and [hark-lsp](https://github.com/hypertext-instruments/hark/blob/main/crates/hark-lsp/README.md)
  for the rest.

Any other editor that speaks the Language Server Protocol can run `hark lsp`.
