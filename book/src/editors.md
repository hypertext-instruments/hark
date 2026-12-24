# Editors

An editor that knows HARK can:

- show errors and warnings while you type, the same ones as [`hark check`](cli/check.md)
- complete the names of fields, functions, patterns and your own rules
- explain the name under the cursor
- format a file, as [`hark fmt`](cli/check.md#hark-fmt) does
- color the rules

All but the last come from the `hark` command, so [install it](installation.md) first. The editor
starts it as `hark lsp`, and you never have to run that yourself. Colors come from a separate
grammar, [tree-sitter-hark](https://github.com/hypertext-instruments/tree-sitter-hark).

## Zed

The [zed-hark](https://github.com/hypertext-instruments/zed-hark) extension has everything. It is
not in Zed's list of extensions yet, so install it from its source. This needs
[Rust from rustup](https://rustup.rs), because Zed builds the extension:

1. Download the source: `git clone https://github.com/hypertext-instruments/zed-hark`
2. In Zed, open the command palette and run `zed: install dev extension`.
3. Choose the `zed-hark` folder. The first time, this can take a minute.

Zed formats a file when you save it if its settings say so:

```json
{
  "languages": {
    "HARK": { "format_on_save": "on" }
  }
}
```

If Zed does not find `hark`, tell it where the program is. Both lines are needed:

```json
{
  "lsp": {
    "hark": {
      "binary": {
        "path": "/path/to/hark",
        "arguments": ["lsp"]
      }
    }
  }
}
```

## Neovim

This needs Neovim 0.12 or newer. Add these lines to `~/.config/nvim/init.lua`:

```lua
vim.filetype.add({ extension = { hark = "hark" } })

-- Errors, completion, help and formatting
vim.lsp.config("hark", {
  cmd = { "hark", "lsp" },
  filetypes = { "hark" },
  root_markers = { ".git" },
})
vim.lsp.enable("hark")

-- Colors
vim.api.nvim_create_autocmd("FileType", {
  pattern = "hark",
  callback = function()
    pcall(vim.treesitter.start)
    vim.bo.commentstring = "// %s"
  end,
})

-- Format when saving
vim.api.nvim_create_autocmd("BufWritePre", {
  pattern = "*.hark",
  callback = function()
    vim.lsp.buf.format({ name = "hark" })
  end,
})
```

For the colors, build the grammar once. This needs a C compiler and the
[`tree-sitter`](https://github.com/tree-sitter/tree-sitter/releases) command:

```sh
git clone https://github.com/hypertext-instruments/tree-sitter-hark
cd tree-sitter-hark
site=~/.local/share/nvim/site
mkdir -p "$site/parser" "$site/queries/hark"
tree-sitter build -o "$site/parser/hark.so"
cp queries/*.scm "$site/queries/hark/"
```

If you use the nvim-treesitter plugin, it can do this for you. See the
[instructions](https://github.com/hypertext-instruments/tree-sitter-hark#neovim).

| To do this | Press |
| --- | --- |
| Explain the name under the cursor | `K` |
| Complete a name, while inserting | `Ctrl-X`, then `Ctrl-O` |
| Go to the next problem | `]d` |
| Show the whole message | `Ctrl-W`, then `d` |

## Helix

Add this to `~/.config/helix/languages.toml`:

```toml
use-grammars = { only = ["hark"] }

[language-server.hark]
command = "hark"
args = ["lsp"]

[[language]]
name = "hark"
scope = "source.hark"
file-types = ["hark"]
comment-token = "//"
block-comment-tokens = { start = "/*", end = "*/" }
indent = { tab-width = 2, unit = "  " }
language-servers = ["hark"]
auto-format = true

[[grammar]]
name = "hark"
source = { git = "https://github.com/hypertext-instruments/tree-sitter-hark", rev = "main" }
```

The first line has to be at the very top of the file. It keeps the commands below from downloading
the grammars of all other languages, which Helix already has. With `auto-format = true`, Helix
formats a file when you save it.

For the colors, build the grammar once. This needs a C compiler:

```sh
git clone https://github.com/hypertext-instruments/tree-sitter-hark
mkdir -p ~/.config/helix/runtime/queries/hark
cp tree-sitter-hark/editors/helix/*.scm ~/.config/helix/runtime/queries/hark/
hx --grammar fetch
hx --grammar build
```

`hx --health hark` shows whether everything was found. It is normal that the queries for text objects
and indentation are missing. On some systems, such as Arch Linux, the command is `helix` and not
`hx`.

| To do this | Press |
| --- | --- |
| Explain the name under the cursor | `Space`, then `k` |
| Complete a name, while inserting | It opens by itself, or `Ctrl-X` |
| Go to the next problem | `]d` |
| List all problems of the file | `Space`, then `d` |

## Other editors

Any editor that speaks the
[Language Server Protocol](https://microsoft.github.io/language-server-protocol/) can use HARK. Look
for how to add a language server, and give it these:

| Setting | Value |
| --- | --- |
| Command | `hark` |
| Argument | `lsp` |
| Files | `*.hark` |
| Connection | Standard input and output |

There is no extension for Visual Studio Code or the JetBrains editors yet.

## If it does not work

- **Nothing happens.** Run `hark --version` in a terminal. If that fails, the editor does not find
  `hark` either. If it works, the editor may have been started with another `PATH`. Start it from
  the same terminal to find out.
- **Errors, but no completion.** Completion needs version 0.3.0 or newer.
- **Everything but colors.** The grammar is not installed. It is separate from `hark`.
- **A name from another file is unknown.** The file has to [include](rules/files.md) the other one, or
  the file that includes both has to be open.
