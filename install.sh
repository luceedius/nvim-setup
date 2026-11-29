#!/usr/bin/env bash
#
# Install this Neovim setup for the current user.
#
# The script symlinks this repository to ~/.config/nvim (or $XDG_CONFIG_HOME/nvim),
# builds the native Rust library that gitdeck uses, installs the plugins
# at the versions pinned in lazy-lock.json, and builds the Treesitter parsers.
#
# Usage: ./install.sh [--no-build] [--no-plugins] [-h|--help]

set -euo pipefail

MIN_NVIM="0.12"

REPO_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd -P)"
CONFIG_HOME="${XDG_CONFIG_HOME:-$HOME/.config}"
TARGET="$CONFIG_HOME/nvim"

DO_BUILD=1
DO_PLUGINS=1
DO_PARSERS=1

info() { printf '\033[1;34m==>\033[0m %s\n' "$*"; }
warn() { printf '\033[1;33mwarning:\033[0m %s\n' "$*" >&2; }
die() { printf '\033[1;31merror:\033[0m %s\n' "$*" >&2; exit 1; }

usage() {
  cat <<EOF
Usage: ./install.sh [options]

Symlinks this repository to $TARGET, builds the native libraries
(gitdeck and mdview) with cargo, installs the plugins pinned in lazy-lock.json, and
builds the Treesitter parsers.

Options:
  --no-build     Skip building the Rust libraries (gitdeck and mdview will not work until you build them).
  --no-plugins   Skip installing plugins and Treesitter parsers. lazy.nvim installs the
                 plugins on first launch instead.
  -h, --help     Show this help.
EOF
}

for arg in "$@"; do
  case "$arg" in
    --no-build) DO_BUILD=0 ;;
    --no-plugins) DO_PLUGINS=0 ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; die "unknown option: $arg" ;;
  esac
done

# Returns success if version $1 is at least version $2.
version_ge() {
  [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]
}

check_prerequisites() {
  info "Checking prerequisites"

  command -v git >/dev/null || die "git is required but was not found."
  command -v nvim >/dev/null || die "Neovim is required but was not found. Install it first (macOS: brew install neovim)."

  local nvim_version
  nvim_version="$(nvim --version | head -n1 | sed -E 's/^NVIM v([0-9]+\.[0-9]+(\.[0-9]+)?).*/\1/')"
  version_ge "$nvim_version" "$MIN_NVIM" ||
    die "Neovim $MIN_NVIM or newer is required, but found $nvim_version."

  if ! command -v rg >/dev/null; then
    warn "ripgrep (rg) was not found. Live grep in Telescope will not work. (macOS: brew install ripgrep)"
  fi
  if [ "$DO_PLUGINS" -eq 1 ]; then
    if ! command -v cc >/dev/null; then
      warn "No C compiler was found, so Treesitter parsers will not be built."
      DO_PARSERS=0
    fi
    if ! command -v tree-sitter >/dev/null; then
      warn "The tree-sitter CLI was not found, so Treesitter parsers will not be built. (macOS: brew install tree-sitter-cli)"
      DO_PARSERS=0
    fi
  fi
  if [ "$DO_BUILD" -eq 1 ] && ! command -v cargo >/dev/null; then
    warn "cargo was not found, so the Rust libraries will not be built. Install Rust from https://rustup.rs and run this script again."
    DO_BUILD=0
  fi
}

link_config() {
  info "Linking $TARGET -> $REPO_DIR"
  mkdir -p "$CONFIG_HOME"

  if [ -L "$TARGET" ] && [ "$(cd "$TARGET" 2>/dev/null && pwd -P)" = "$REPO_DIR" ]; then
    echo "    Already linked."
    return
  fi

  if [ -e "$TARGET" ] || [ -L "$TARGET" ]; then
    local backup
    backup="$TARGET.bak.$(date +%Y%m%d-%H%M%S)"
    echo "    $TARGET already exists. Moving it to $backup"
    mv "$TARGET" "$backup"
  fi

  ln -s "$REPO_DIR" "$TARGET"
}

build_native() {
  [ "$DO_BUILD" -eq 1 ] || return 0
  info "Building the native libraries for gitdeck and mdview (the first build can take a few minutes)"
  cargo build --release --manifest-path "$REPO_DIR/rust/Cargo.toml"
}

# Runs Neovim headless with the given arguments. Neovim prints a long progress
# log, so keep it in a file and show it only on failure.
run_nvim_quietly() {
  local log
  log="$(mktemp)"
  if nvim --headless "$@" >"$log" 2>&1; then
    rm -f "$log"
  else
    cat "$log" >&2
    rm -f "$log"
    return 1
  fi
}

install_plugins() {
  [ "$DO_PLUGINS" -eq 1 ] || return 0
  info "Installing plugins at the versions in lazy-lock.json"
  # init.lua clones lazy.nvim on first start. "Lazy! restore" then installs
  # every plugin at its locked commit and waits for it to finish.
  run_nvim_quietly "+Lazy! restore" +qa ||
    die "Plugin installation failed. Run :Lazy restore inside Neovim to retry."
}

install_parsers() {
  [ "$DO_PLUGINS" -eq 1 ] && [ "$DO_PARSERS" -eq 1 ] || return 0
  info "Building Treesitter parsers (this can take a few minutes)"
  run_nvim_quietly \
    "+lua assert(require('nvim-treesitter').install(require('config.parsers')):wait(600000))" +qa ||
    die "Building Treesitter parsers failed. Run :TSInstall inside Neovim to see why."
}

check_prerequisites
link_config
build_native
install_plugins
install_parsers

info "Done. Start Neovim with: nvim"
echo "    On the first Lua or Markdown file you open, Mason installs lua-language-server and marksman."
