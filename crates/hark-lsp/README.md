# hark-lsp

The [language server](https://microsoft.github.io/language-server-protocol/) for
[HARK](https://github.com/hypertext-instruments/hark) rules. It is a part of the `hark` command,
so there is nothing else to install:

```
cargo install --locked hark-cli
```

An editor starts it with `hark lsp` and talks to it on standard input and output. It gives:

- the errors and warnings of `hark check`, while you type
- formatting, as `hark fmt` does it
- completion of fields, functions, patterns, keywords and the names that your rules define
- the type and a description of the name under the cursor

Included files are read from the editor if they are open there, even if they are not saved. A
file that another open file includes is checked as a part of that one, since it may use what is
defined there.

For highlighting, see
[tree-sitter-hark](https://github.com/hypertext-instruments/tree-sitter-hark).

## Neovim

Needs Neovim 0.11 or newer. In `init.lua`:

```lua
vim.filetype.add({ extension = { hark = "hark" } })
vim.lsp.config("hark", {
  cmd = { "hark", "lsp" },
  filetypes = { "hark" },
  root_markers = { ".git" },
})
vim.lsp.enable("hark")
```

To format when saving, add:

```lua
vim.api.nvim_create_autocmd("BufWritePre", {
  pattern = "*.hark",
  callback = function()
    vim.lsp.buf.format({ name = "hark" })
  end,
})
```

## Helix

In `~/.config/helix/languages.toml`:

```toml
[language-server.hark]
command = "hark"
args = ["lsp"]

[[language]]
name = "hark"
scope = "source.hark"
file-types = ["hark"]
comment-token = "//"
indent = { tab-width = 2, unit = "  " }
language-servers = ["hark"]
auto-format = true
```

If there is a `[[language]]` for HARK already, add only the last two lines to it.
