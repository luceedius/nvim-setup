# nvim-setup

A keyboard-first Neovim configuration for coding and technical writing. It uses [lazy.nvim](https://github.com/folke/lazy.nvim) for plugins and adds LSP, completion, formatting, a fuzzy finder, and a Rust-backed Git workspace popup called **gitdeck**.

## Features

- Monokai Pro color scheme, a file tree, a buffer tab bar, and a statusline.
- Telescope for finding files, searching text, and browsing buffers, keymaps, and diagnostics.
- A search panel (`grug-far.nvim`) that keeps its results and scroll position while you open files, and can replace text across projects.
- LSP through `nvim-lspconfig` and Mason (Lua and Markdown), plus `rustaceanvim` for Rust.
- Completion with `nvim-cmp`, and formatting with `conform.nvim`.
- Built for large workspaces: rust-analyzer, formatting, and linting run only when you ask. See the large workspace section of [NVIM_SETUP.md](NVIM_SETUP.md).
- **gitdeck**: a floating popup that shows every Git repository under the current directory. You can stage, unstage, and discard changes, and browse each repository's commit graph. The Git work happens in a native Rust library.
- **mdview**: a rendered view of a Markdown file (`<leader>mp`). Tables wrap long cells and honor `<br>`, and the colors come from your color scheme, including code blocks. The view opens as a buffer in the current window. The source buffer stays plain text. The layout comes from the [mdcat](https://github.com/BIRSAx2/mdcat) library, wrapped in a native Rust library.
- Spell checking in Markdown files.

For the full list of plugins and keybindings, read [NVIM_SETUP.md](NVIM_SETUP.md).

## Requirements

| Tool | Needed for | Required |
| --- | --- | --- |
| [Neovim](https://neovim.io) 0.12 or newer | Everything | Yes |
| `git` | Installing plugins | Yes |
| [Rust](https://rustup.rs) (`cargo`) 1.95 or newer | Building the native libraries | For gitdeck and mdview |
| [`tree-sitter` CLI](https://github.com/tree-sitter/tree-sitter/blob/master/crates/cli/README.md) 0.26.1 or newer | Building Treesitter parsers | Recommended |
| A C compiler (`cc`) | Building Treesitter parsers | Recommended |
| [`mdcat`](https://github.com/BIRSAx2/mdcat) | Markdown view when the native library is not built (for example on Termux) | Optional |
| [ripgrep](https://github.com/BurntSushi/ripgrep) (`rg`) | Live grep in Telescope and the search panel | Recommended |
| [stylua](https://github.com/JohnnyMorganz/StyLua) | Formatting Lua files | Optional |
| `markdownlint-cli2` or `markdownlint` | Linting Markdown files | Optional |

On macOS with Homebrew, you can install the main tools with:

```bash
brew install neovim ripgrep rustup tree-sitter-cli
rustup-init
```

I developed and tested this setup on macOS (Apple Silicon). The install script and the config also handle Linux, but I have not tested it there.

## Install

Clone the repository anywhere you like, then run the install script:

```bash
git clone https://github.com/luceedius/nvim-setup.git ~/projects/nvim-setup
cd ~/projects/nvim-setup
./install.sh
```

The script does five things:

1. Checks that Neovim, git, and your other tools are present, and warns about anything that is missing.
2. Creates a symlink from `~/.config/nvim` to the cloned repository. If `~/.config/nvim` already exists, the script moves it to `~/.config/nvim.bak.<timestamp>` first. It never deletes anything.
3. Builds the native libraries (gitdeck and mdview) with `cargo build --release`.
4. Installs every plugin at the exact version pinned in `lazy-lock.json`.
5. Builds the Treesitter parsers for Lua, Vim, Rust, TOML, Markdown, and Svelte.

Because the config is a symlink, you edit the files in the cloned repository and the changes take effect right away. You can commit and push from the same directory.

The script respects `XDG_CONFIG_HOME`. If you set it, the symlink goes to `$XDG_CONFIG_HOME/nvim`.

### Options

| Option | Effect |
| --- | --- |
| `--no-build` | Skip the Rust build. gitdeck will not work until you build it. |
| `--no-plugins` | Skip plugin and parser installation. lazy.nvim installs the plugins the first time you start Neovim. |
| `-h`, `--help` | Show the usage text. |

You can run the script again at any time. If the symlink is already correct, the script leaves it alone and only rebuilds and reinstalls.

### First launch

Start Neovim with `nvim`. The first time you open a Lua or Markdown file, Mason downloads `lua-language-server` and `marksman`. This needs a network connection and takes a short while.

Rust support uses the `rust-analyzer` from your active Rust toolchain. Mason does not install it. If it is missing, run `rustup component add rust-analyzer`.

rust-analyzer does not start by itself. Open a Rust file and press `<space>ls` to start it for that repository. At most two repositories stay loaded at once.

## Updating

Pull the latest changes and run the script again:

```bash
cd ~/projects/nvim-setup
git pull
./install.sh
```

To move plugins to newer versions, run `:Lazy update` inside Neovim. This rewrites `lazy-lock.json`, so commit the result if you want other machines to get the same versions.

## Uninstall

Remove the symlink. This does not touch the cloned repository:

```bash
rm ~/.config/nvim
```

If the script made a backup of an earlier config, move `~/.config/nvim.bak.<timestamp>` back to `~/.config/nvim`.

Neovim keeps its plugins and state outside the repository. To remove those as well, delete `~/.local/share/nvim`, `~/.local/state/nvim`, and `~/.cache/nvim`.

## Repository layout

```text
.
├── init.lua              Entry point: loads settings, bootstraps lazy.nvim
├── lazy-lock.json        Pinned plugin versions
├── lua/
│   ├── config/           Options, keymaps, autocommands, Rust settings, parser list
│   ├── plugins/          lazy.nvim plugin specs
│   ├── gitdeck/          The Git workspace popup (Lua side)
│   ├── mdview/           The rendered Markdown view (Lua side)
│   └── kit/              Shared UI helpers and the native library loader
├── rust/                 Cargo workspace for the native libraries
├── spell/                Personal spell file (not tracked by Git)
├── NVIM_SETUP.md         Keybindings and usage guide
├── install.sh            Install script
└── LICENSE               WTFPL
```

## Troubleshooting

**`gitdeck_native: native module not built`, or the same message for `mdview_native`.** The Rust libraries are missing. Install Rust, then run `./install.sh` again, or build it by hand:

```bash
cargo build --release --manifest-path ~/.config/nvim/rust/Cargo.toml
```

**Plugins did not install.** Open Neovim and run `:Lazy restore`. Then run `:checkhealth lazy` if it still fails.

**Syntax highlighting is missing for Rust or TOML.** The parsers need the `tree-sitter` CLI and a C compiler. Install them, then run `:TSInstall rust toml` or `./install.sh` again. Run `:checkhealth nvim-treesitter` to see what is missing.

**A language server is missing.** Run `:Mason` to see what is installed, and `:LspInfo` to see what is attached to the current buffer.

**A formatter does not run.** Run `:ConformInfo`. Make sure `stylua` (Lua) or `rustfmt` (Rust) is on your `PATH`.

## License

[WTFPL](LICENSE). Do what you want.

The native Markdown view links against `pulldown-cmark-mdcat`, which is licensed under MPL-2.0 and Apache-2.0.
