#!/usr/bin/env bash
# Galaxis Funscriptor — one-time Mac setup. Safe to run again: it skips anything already installed.
# Run from the app folder:   bash scripts/setup-mac.sh
set -euo pipefail

cd "$(dirname "$0")/.."
step() { printf '\n\033[1m▸ %s\033[0m\n' "$1"; }
ok() { printf '  ✓ %s\n' "$1"; }

step "Xcode Command Line Tools"
if xcode-select -p >/dev/null 2>&1; then
  ok "installed"
else
  xcode-select --install || true
  echo "  A window has opened to install the Command Line Tools."
  echo "  Finish that install, then run this script again."
  exit 1
fi

step "Homebrew"
if ! command -v brew >/dev/null 2>&1; then
  for b in /opt/homebrew/bin/brew "$HOME/.homebrew/bin/brew" /usr/local/bin/brew; do
    if [ -x "$b" ]; then eval "$("$b" shellenv)"; break; fi
  done
fi
if command -v brew >/dev/null 2>&1; then
  ok "$(brew --version | head -1)"
else
  echo "  Homebrew not found. Install it from https://brew.sh, then run this script again."
  exit 1
fi

step "Node.js (20 or newer)"
if command -v node >/dev/null 2>&1 && [ "$(node -p 'process.versions.node.split(".")[0]')" -ge 20 ]; then
  ok "node $(node --version)"
else
  brew install node
  ok "node $(node --version)"
fi

step "Rust"
# Pick up an existing install that isn't on PATH yet (rustup's own or Homebrew's).
for d in "$HOME/.cargo/bin" "$(brew --prefix rustup 2>/dev/null)/bin"; do
  if [ -d "$d" ]; then export PATH="$d:$PATH"; fi
done
if command -v cargo >/dev/null 2>&1 && cargo --version >/dev/null 2>&1; then
  ok "$(cargo --version)"
elif command -v rustup >/dev/null 2>&1; then
  # rustup is installed (e.g. via Homebrew) but has no toolchain yet.
  rustup default stable
  RB="$(dirname "$(command -v rustup)")"
  grep -qs "$RB" "$HOME/.zprofile" || echo "export PATH=\"$RB:\$PATH\"" >> "$HOME/.zprofile"
  ok "$(cargo --version)"
else
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y
  . "$HOME/.cargo/env"
  ok "$(cargo --version)"
fi

step "mpv and ffmpeg"
if brew list mpv >/dev/null 2>&1; then
  ok "installed"
else
  brew install mpv
  ok "installed"
fi

if command -v ffmpeg >/dev/null 2>&1; then ok "ffmpeg installed"; else brew install ffmpeg; ok "ffmpeg installed"; fi

step "App packages"
npm install --no-audit --no-fund
ok "installed"

step "Engine build and tests"
npm run engine
npm test

printf '\n\033[1mAll set.\033[0m Open a new Terminal window (so Rust is on your PATH), then:\n\n  npm run dev\n\n'
