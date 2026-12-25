# Neovim Setup Documentation

## Overview

This is a minimal, keyboard-first Neovim configuration optimized for coding and technical writing. It focuses on essential tools: LSP, completion, linting, and file navigation. The setup is designed to be learnable and maintainable.

---

## Quick Start

### Opening This Documentation
- Press `<leader>?` then `:` then type `view NVIM_SETUP.md` (or use `<leader>h` for which-key help)

### Essential Daily Shortcuts

**Most Used (Muscle Memory Priority):**
- `<leader>ff` - Find files
- `<leader>fg` - Live grep (search text)
- `<leader>fp` - Search panel (results stay open)
- `<leader>mp` - Rendered Markdown view (tables, code blocks)
- `<leader>e` - Toggle file tree
- `<space>` + key - Most commands use space (leader) prefix

---

## Plugins Installed

### Visual & Navigation
- **monokai-pro.nvim** - Color scheme
- **nvim-tree.lua** - File explorer tree on left side
- **bufferline.nvim** - Buffer tab bar across the top
- **lualine.nvim** - Statusline with git, diagnostics, file info, and cursor position
- **telescope.nvim** - Fuzzy finder for files, text, buffers
- **grug-far.nvim** - Search panel that keeps its results, with search and replace
- **trouble.nvim** - Persistent tree view for diagnostics, quickfix, and location lists
- **diffview.nvim** - Git diff views for staged and unstaged files
- **which-key.nvim** - Shows available keybindings (press `<leader>?` or `<leader>h`)

### Code Intelligence
- **nvim-lspconfig** - Language server protocol support (enables goto definition, references, hover docs, renaming)
- **mason.nvim** + **mason-lspconfig.nvim** - Auto-install and manage language servers
- **rustaceanvim** - Rust language tooling backed by rust-analyzer from the active toolchain
  - Rust is intentionally not installed through Mason, to avoid toolchain mismatches
  - Installed Mason servers: Lua, Markdown
- **nvim-cmp** - Autocompletion menu
- **nvim-treesitter** - Syntax highlighting and smart indentation

### Code Quality
- **conform.nvim** - Code formatter, run by hand with `<leader>lf` (no format on save)
  - Lua: stylua
  - Rust: rustfmt
- **nvim-lint** - Linter for markdown, run by hand with `<leader>lc` in a Markdown buffer (no automatic runs)
  - Markdownlint (if available)

### Editing Productivity
- **Comment.nvim** - Toggle comments with `gc` (visual mode friendly)
- **kylechui/nvim-surround** - Manage surrounding characters (quotes, brackets)
- **vim-markdown** - Markdown-specific plugins with **tabular** for table formatting
- **mdview** - Rendered, read-only view of a Markdown buffer (native Rust, built on the mdcat library)

### Git Integration
- **gitsigns.nvim** - Shows git change markers (added/modified/deleted lines) on the left
- **gitdeck** - Floating multi-repo git workspace (native Rust core) for the current working directory

---

## Keybindings by Category

All main commands use `<leader>` (Space) prefix for easy discoverability.

### Finding & Navigation (Telescope)
**Note:** First use of any `<leader>f` keybinding will load Telescope (lazy-loaded for performance). All searches use **fuzzy matching** (type characters in sequence; "reqre" matches "require").

```
<leader>ff   Find files (fuzzy)
<leader>fg   Live grep (fuzzy search text in files)
<leader>fb   List open buffers
<leader>fh   Search help tags
<leader>fk   Show keymaps
<leader>fd   Show diagnostics
<leader>fs   Grep word under cursor
<leader>fr   Resume last picker
```

### Search panel (grug-far)
A split on the right with a search box, a replace box, a files filter, a paths box, and the results below. The results stay when you open a file, so you can work through them one by one.

```
<leader>fp   Show the panel. Inside the panel, hide it
<leader>fP   Show the panel, limited to the project of the current file
<leader>fw   Show the panel with the word under the cursor (or the selection)
```

Search from your workspace root to cover every project. Type `a/ b/` in the Paths box to limit the search to some projects.

Inside the panel:

```
Enter        Open the result in the previous window (the panel stays)
<Up>/<Down>  Open the previous or next result
,i           Preview the result in a floating window
,q           Send the results to the quickfix list
,r           Replace everything (use ,s to replace one line)
,t / ,a      Open the search history / save this search
,c           Close the panel and discard its results
g?           Show every key
```

Hiding the panel with `<leader>fp` keeps the query, the results and the scroll position. Closing it with `,c` does not. The panel's own keys start with `,` and not with Space, so your `<leader>` keys keep working inside it.

### Markdown preview (mdview)
The Markdown source stays plain text. To read a document as it will look, open the rendered view:
```
<leader>mp   Show the rendered view in this window (press again to go back to the source)
:MdView      The same; pass buffer, split or tab to choose the layout
```
Inside the view:
```
q / <Esc>    Close the view and show the Markdown again
r            Render again from the buffer (the view is a snapshot)
```
The view is an ordinary buffer named `mdview://<file>`. By default it takes the place of the Markdown in the current window, so you can switch back with `q`, `<C-^>`, or `:b`. The layouts `split` and `tab` open it beside the source or in a new tab.

Long table cells wrap inside their column, and `<br>` starts a new line in a cell. The view lays itself out again when you resize the window. Text is at most 110 columns wide. To change the layout or width, call `require('mdview').setup({ layout = 'split', max_width = 100 })` in `init.lua`.

**Colors.** The view uses the highlight groups of your color scheme. Headings use `@markup.heading.N.markdown`, links use `@markup.link.label`, and inline code uses `@markup.raw.markdown_inline`. Code blocks use the same groups as Treesitter: `@keyword`, `@string`, `@function`, `@comment`, and so on. The table `ROLES` in `lua/mdview/init.lua` lists every role and the groups that supply its color. The colors follow `:colorscheme` changes.

The view needs the native library; see "Git" below for the build command, which builds both libraries. Images are shown as their alt text.

**Without the native library** (for example on Termux, when the Rust build fails), mdview uses the `mdcat` command if it is on your `PATH`. Install it with `cargo install mdcat` or your package manager. The output goes to a terminal buffer, so its width is fixed when the view opens. Resizing the window does not lay it out again; press `r` to open it again at the new width. The tables look the same, but the colors come from your terminal palette and do not follow the color scheme.

### Diagnostics (Trouble)
```
<leader>xx   Toggle workspace diagnostics tree
<leader>xX   Toggle current-buffer diagnostics tree
<leader>xq   Toggle quickfix tree
<leader>xl   Toggle location-list tree
```

### File Tree (nvim-tree)
```
<leader>e    Toggle file tree
<leader>E    Reveal current file in tree
```

### Git
```
<leader>gs   Toggle the gitdeck popup
```

Inside the popup:
```
<CR> / double-click   Open file (or toggle a repo / group)
l / h                 Expand (l on a repo also selects it) / collapse (h on a file jumps to its parent)
s                     Stage the unstaged changes of the file, group or repo under the cursor
u                     Unstage the staged changes of the file, group or repo under the cursor
x                     Discard unstaged changes (asks first; skips conflicted files and submodules)
?                     Show these keys
q / <Esc>             Hide the popup
<Tab>                 Next pane
```

The second pane (focus it with `<Tab>`) shows the selected repo's commit graph:
```
<CR>                  Open the commit's diff (interim; a commit view replaces it later)
c                     Compare the commit with the working tree; two selected rows compare each other
y                     Yank the full commit hash
a                     Toggle all branches / current branch
/                     Search commit messages
g?                    Show the graph keys
q / <Esc>             Hide the popup
```
Selecting a repo in the workspace pane (`l` or `<CR>`) loads its graph. Rows show the lane gutter, the message, branch/tag pills and a right-aligned author, short hash and age; when the repo is dirty, an "Uncommitted changes" row sits above HEAD with staged/unstaged counts. Scrolling near the end loads the next page automatically.

gitdeck scans the current working directory and its direct child directories for Git repositories, listed alphabetically, with staged and unstaged files separate. The root follows `:cd`: each time the popup opens it lists the repos under the current cwd. Initialized submodules are nested under their parent repo, recursively; in the parent, a moved or dirty submodule is one row (`new commits` / `modified content`) that can be staged like a file. A repo's branch is shown only when it differs from its default branch. The pane updates by itself when the index changes outside nvim, and a deleted repo drops out of the list.

gitdeck and mdview need native libraries. Build them once (`install.sh` does this when `cargo` is installed):
```
cargo build --release --manifest-path ~/.config/nvim/rust/Cargo.toml
```

Until the review buffer lands, `<CR>` on a tracked file opens it through diffview (`:DiffviewOpen`), which stays installed for that purpose (each open replaces the previous diffview tab); untracked files open as plain buffers.

### Buffers
```
<leader>bb   Pick a buffer from the tab bar
<leader>bc   Close the current buffer
<leader>bn   Next buffer
<leader>bp   Previous buffer
<leader>q    Close window/buffer
<leader>w    Save buffer
```

### Language (the same keys in every filetype)
```
<leader>ls   Start the language server
<leader>lS   Stop the language server
<leader>lf   Format buffer
<leader>lc   Check (a manual check run)
<leader>lC   Cancel a running check
<leader>lr   Rename symbol
<leader>la   Code action
<leader>le   Extra actions that only this language has

gd           Go to definition
gr           Show references (all usages)
K            Hover documentation
zg           Add word to spellfile (spell checking)
```

Each key does the right thing for the filetype of the current buffer. If a language has nothing for a key, the key tells you so. Today `<leader>lc` runs flyCheck in Rust and markdownlint in Markdown, `<leader>ls` starts rust-analyzer in Rust, and `<leader>le` offers "Reload workspace" in Rust and "Format table" in Markdown.

To give a new language its own check or extra actions, call `require('config.lang').register('<filetype>', { ... })`. See `lua/config/lang.lua`.

### UI & Configuration
```
<leader>?    Show which-key help (all keybindings)
<leader>h    Show which-key help (alternative)
<leader>sv   Reload Neovim config
<M-CR>       Open action menu (context-aware)
<M-Enter>    Open action menu (alternative)
```

### Core Vim Basics (No Leader)
```
:q           Quit
:w           Write/save
:wq          Write and quit
:e <file>    Open file
:Telescope   Open telescope (fuzzy finder)
```

---

## VS Code to Vim Transition Guide

### Command Palette Equivalent
- **VS Code:** `Ctrl+Shift+P`
- **Vim:** `:` (command mode) or `<leader>?` (which-key help to browse keybindings)
- **Example:** Type `:edit myfile.lua` to open a file

### File Explorer
- **VS Code:** `Ctrl+B` toggles sidebar
- **Vim:** `<leader>e` toggles file tree

### Find & Replace
- **VS Code:** `Ctrl+H`
- **Vim:** `:s/old/new/g` (current line) or `:%s/old/new/g` (whole file)
- **Vim Alternative:** `<leader>fg` (live grep to find) + `<leader>lr` (rename symbol for code)

### Search File
- **VS Code:** `Ctrl+P`
- **Vim:** `<leader>ff`

### Search in Project
- **VS Code:** `Ctrl+Shift+F`
- **Vim:** `<leader>fg`

### Go to Definition
- **VS Code:** `F12` or `Ctrl+Click`
- **Vim:** `gd`

### Find All References
- **VS Code:** `Shift+Alt+F12` or right-click → References
- **Vim:** `gr`

### Rename Symbol
- **VS Code:** `F2`
- **Vim:** `<leader>lr`

### Code Actions
- **VS Code:** `Ctrl+.`
- **Vim:** `<leader>la`

### Format Code
- **VS Code:** `Shift+Alt+F`
- **Vim:** `<leader>lf` (formatting is manual; nothing formats on save)

### Comment Toggle
- **VS Code:** `Ctrl+/`
- **Vim:** `gc` in visual mode, or `gcc` on current line

### Delete Line
- **VS Code:** `Ctrl+Shift+K`
- **Vim:** `dd`

### Duplicate Line
- **VS Code:** `Ctrl+D` or `Alt+Down`
- **Vim:** `yyp` (copy line, paste below)

### Move Line Up/Down
- **VS Code:** `Alt+Up/Down`
- **Vim:** `ddkP` (delete, move up, paste) or `:m-2` (move line up)

---

## Essential Vim Commands

### Movement
```
h j k l      Left, down, up, right (use this, not arrows)
w            Jump to start of next word
b            Jump to start of previous word
e            Jump to end of word
0            Jump to start of line
$            Jump to end of line
gg           Jump to start of file
G            Jump to end of file
{number}G    Jump to line number (e.g., 42G goes to line 42)
Ctrl+f       Page down
Ctrl+b       Page up
```

### Editing
```
i            Insert mode (before cursor)
a            Insert mode (after cursor)
I            Insert at beginning of line
A            Insert at end of line
o            New line below and insert
O            New line above and insert
x            Delete character
dd           Delete line
d{motion}    Delete (e.g., dw = delete word, d$ = delete to end of line)
c{motion}    Change/replace (e.g., cw = change word)
y            Yank/copy
p            Paste after cursor
P            Paste before cursor
u            Undo
Ctrl+r       Redo
.            Repeat last command
```

### Visual Mode
```
v            Enter visual mode (character selection)
V            Enter visual mode (line selection)
Ctrl+v       Enter visual mode (block selection)
d            Delete selection
y            Copy selection
p            Paste
~            Toggle case
```

### Search & Replace
```
/            Search forward
?            Search backward
n            Next match
N            Previous match
:s/old/new   Replace on current line
:s/old/new/g Replace all on current line
:%s/old/new/g Replace all in file
```

### Registers & Marks
```
"a           Use register 'a' (e.g., "ay to copy to register a)
ma           Set mark 'a' at current position
'a           Jump to mark 'a'
```

### Window Navigation
```
Ctrl+w + w   Cycle through windows
Ctrl+w + h/j/k/l Split navigation
:split       Split horizontally
:vsplit      Vertical split
:q           Close current window
```

---

## Configuration Files

All configuration is in `~/.config/nvim/lua/`:

- **init.lua** - Entry point, loads config
- **config/options.lua** - Vim settings (numbers, tabs, search behavior)
- **config/keymaps.lua** - Custom keybindings
- **mdview/init.lua** - The rendered Markdown view
- **config/autocmds.lua** - Auto-commands (spell check in markdown, etc.)
- **plugins/core.lua** - All plugin definitions
- **plugins/gitsigns.lua** - Git integration

Reload config with `<leader>sv` or manually: `:source ~/.config/nvim/init.lua`

---

## LSP (Language Server) Setup

Three language servers installed:
- **lua_ls** - Lua development
- **rust-analyzer** - Rust development through rustaceanvim and the active Rust toolchain
- **marksman** - Markdown intelligence

The statusline shows the language servers attached to the current buffer. It is hidden when no server is attached, shows the current work (indexing, percentage, and so on) while a server is busy, and shows `running` once the server is ready.

### LSP Keybindings (When in a File With LSP)
```
gd           Go to definition
gr           Show references
K            Hover documentation
<leader>lr   Rename symbol
<leader>la   Code action
<leader>lf   Format code
```

These and the other `<leader>l` keys are listed in the Language section above.

### Large Rust Workspace Workflow

Nothing in the Rust setup runs on its own. Opening a Rust file gives you treesitter highlighting only. You start rust-analyzer when you want it, and you run checks when you want them.

```vim
<leader>ls   " start rust-analyzer for the repository of this buffer
<leader>lS   " stop rust-analyzer
<leader>lc   " run rust-analyzer flyCheck (a cargo check of the current package)
<leader>lC   " cancel the flyCheck
<leader>le   " extra actions, such as "Reload workspace"
```

**One server, two repositories.** rustaceanvim runs a single rust-analyzer and adds each repository you start to it as a workspace folder. At most two repositories stay loaded. When you press `<leader>ls` in a third repository, the repository that was loaded first is unloaded and its buffers lose their LSP. Files that you open in a loaded repository attach to the server by themselves. To change the limit, edit `MAX_LOADED_ROOTS` in `lua/config/rust.lua`.

**Stale diagnostics.** Diagnostics from the last flyCheck stay on screen while you edit. They update the next time you run `<leader>lc`.

**Settings that keep the machine cool.** The config sets these on purpose:

- Cache priming is off, so rust-analyzer does not warm every crate at startup.
- rust-analyzer uses 4 threads and keeps 64 syntax trees in memory.
- A change to `Cargo.toml` or `Cargo.lock` does not reload the workspace. Run `:RustLsp reloadWorkspace` after you change dependencies or switch branches.
- Code lenses are off.
- On macOS, rust-analyzer and the cargo processes that it starts run under `taskpolicy -c utility`. On Linux, they run under `nice -n 10`. This keeps the editor responsive and the fans quieter. To remove it, edit `server_cmd` in `lua/config/rust.lua`.

Environment variables for one-off changes:

```bash
export RA_NUM_THREADS=8                # more threads than the default 4
export RA_CACHE_PRIMING_THREADS=4      # turns cache priming on, with 4 threads
```

**Linked projects.** To make rust-analyzer analyze several crates together, set `RA_LINKED_PROJECTS`. Values are colon-separated and can be directories that contain `Cargo.toml` or direct `Cargo.toml` paths. When this is set, rust-analyzer uses the directory where Neovim was started as its root, and relative entries are resolved from that directory:

```bash
export RA_LINKED_PROJECTS='services/api:services/billing:crates/shared-types'
nvim .
```

**Compile checks outside Neovim.** For a full check, use a separate terminal pane:

```bash
cargo check -p api -p billing -p shared-types --keep-going
cargo check --workspace --all-targets --keep-going
```

To see how many rust-analyzer processes are running:

```bash
pgrep -af 'rust-analyzer'
```

You should see one rust-analyzer for each Neovim process.

---

## Spell Checking

Markdown files have spell checking enabled automatically.

### Adding Custom Words
**Quick Method (Recommended):**
1. While viewing a misspelled word, press `zg` to add it to spellfile
2. Press `zw` to mark as wrong (undo of `zg`)

**Manual Method:**
```bash
# Edit your custom words file
nvim ~/.config/nvim/spell/en.utf-8.add
# One word per line, then inside Vim:
:mkspell! ~/.config/nvim/spell/en.utf-8.add
```

---

## Troubleshooting

### Completions Not Showing
- Ensure LSP is running: `:LspInfo`
- Try `:Mason` to check if Lua/Markdown language servers are installed
- For Rust, ensure `rust-analyzer` is available in the active Rust toolchain or on `$PATH`

### Formatter Not Working
- Check `:ConformInfo` for formatter status
- Ensure formatters are installed (stylua for Lua, rustfmt for Rust)

### File Tree Not Showing
- Try `:NvimTreeToggle` or press `<leader>e`

### Keybindings Not Working
- Check for conflicts: `:map <leader>ff` (shows what's mapped)
- Reload config: `<leader>sv`
- View all bindings: `<leader>?`

---

## Performance Notes

- Plugins use lazy-loading (only load when needed)
- Treesitter provides fast syntax highlighting
- LSP runs asynchronously (won't block editing)
- Git integration is lightweight
- Rust uses rustaceanvim with a manual start (`<leader>ls`), at most two loaded repositories, check-on-save disabled, and a lower process priority
- Formatting (`<leader>lf`) and markdown linting (`<leader>lc`) are manual
- gitdeck refreshes only while its popup is open

---

## What's NOT Included

Intentionally minimal setup. Some popular Vim additions NOT here:
- Terminal emulator (use external terminal instead)
- Git UI (use `git` commands or external tools like lazygit)
- DAP/debugging (use command line or language-specific tools)
- Multiple file operations (use file tree navigation)

This keeps the config maintainable and prevents cognitive overload for learning.

---

## Tips for Learning

1. **Start with movement:** Master `hjkl`, `w`, `b`, `e`, `0`, `$`, `G`
2. **Learn one command per day:** Don't try to memorize everything
3. **Use which-key:** Press `<leader>?` often to see available commands
4. **Practice motions with operators:** `d` (delete), `c` (change), `y` (copy) + motion
5. **Vim mantra:** Prefer native Vim motions over plugins when learning
6. **External reference:** `:help <topic>` inside Vim is excellent

---

*Last Updated: Run `:set modelines=0` if editing this file and wondering about metadata.*
