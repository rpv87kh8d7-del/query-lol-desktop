#!/bin/bash
# Builds FogChamp for this Mac from the newest code on GitHub.
#
#   bash ~/Downloads/build-mac.sh
#
# Everything it downloads (source, Rust, Node) goes into ~/FogChamp-build and
# nothing else on the Mac is changed. Delete that folder to remove it all.
# Run it again to build a newer version; that is much faster.
#
# If Apple's developer tools are too old:  bash ~/Downloads/build-mac.sh --update-tools
# That is the only part that asks for your password, to install Apple's update.

set -euo pipefail

REPO="rpv87kh8d7-del/query-lol-desktop"
WORK="$HOME/FogChamp-build"

say()  { printf '\n==> %s\n' "$*"; }
stop() { printf '\nSTOPPED: %s\n' "$*" >&2; exit 1; }
trap 'printf "\nThe build failed. Copy the last 30 lines or so above and send them to Claude.\n" >&2' ERR

[ "$(uname -s)" = "Darwin" ] || stop "this script is for a Mac."
[ "$(uname -m)" = "arm64" ] || stop "this needs a Mac with an Apple chip (or a Terminal not running under Rosetta)."

# Apple's compiler, Swift included. The recording packages use parts of the
# macOS 26 SDK, so older tools cannot build them, whatever macOS is installed.
NEED_SDK=26
MACOS="$(sw_vers -productVersion)"
FLAG=/tmp/.com.apple.dt.CommandLineTools.installondemand.in-progress

sdk_major() { xcrun --sdk macosx --show-sdk-version 2>/dev/null | cut -d. -f1 | grep -E '^[0-9]+$' || echo 0; }

macos_at_least() { # major minor
  local major minor
  major="$(echo "$MACOS" | cut -d. -f1)"
  minor="$(echo "$MACOS.0" | cut -d. -f2)"
  [ "$major" -gt "$1" ] || { [ "$major" -eq "$1" ] && [ "$minor" -ge "$2" ]; }
}

if [ "${1:-}" = "--update-tools" ]; then
  macos_at_least 15 6 || stop "macOS $MACOS is too old for Apple's version $NEED_SDK tools, which need macOS 15.6 or later. Update macOS first (System Settings > General > Software Update)."
  say "Asking Apple for the newest Command Line Tools (can take a minute)"
  touch "$FLAG" # makes macOS offer them, as Homebrew's installer does
  LABEL="$(softwareupdate --list 2>&1 | sed -n 's/^.*Label: \(Command Line Tools.*\)$/\1/p' | sort -V | tail -n 1)" || LABEL=""
  if [ -z "$LABEL" ]; then
    rm -f "$FLAG"
    stop "Apple offered no update. Get \"Command Line Tools for Xcode 26\" from https://developer.apple.com/download/all/ (free Apple account), install it, then run this script again."
  fi
  say "Installing: $LABEL"
  echo "macOS asks for your Mac password. Nothing shows while you type it."
  sudo softwareupdate --install "$LABEL" --verbose || { rm -f "$FLAG"; stop "the installation did not finish."; }
  rm -f "$FLAG"
  [ "$(sdk_major)" -ge "$NEED_SDK" ] || stop "installed, but the tools are still version $(sdk_major). Send this to Claude, with your macOS version: $MACOS."
  say "Apple's tools are up to date. Now run: bash $0"
  exit 0
fi

if [ "$(sdk_major)" -lt "$NEED_SDK" ]; then
  # A full Xcode may be newer than the separate tools.
  for x in /Applications/Xcode*.app; do
    [ -d "$x/Contents/Developer" ] || continue
    if [ "$(DEVELOPER_DIR="$x/Contents/Developer" sdk_major)" -ge "$NEED_SDK" ]; then
      export DEVELOPER_DIR="$x/Contents/Developer"
      say "Using $x"
      break
    fi
  done
fi
if [ "$(sdk_major)" -lt "$NEED_SDK" ]; then
  macos_at_least 15 6 || stop "Apple's tools must be version $NEED_SDK or newer, and those need macOS 15.6 or later. This Mac has macOS $MACOS. Update macOS first, or tell Claude."
  stop "Apple's Command Line Tools here are version $(sdk_major); version $NEED_SDK or newer is needed. Update them with:  bash $0 --update-tools"
fi

# The app was called QueryLoL: keep its downloads, drop its compiled parts.
OLD_WORK="$HOME/QueryLoL-build"
if [ -d "$OLD_WORK" ] && [ ! -e "$WORK" ]; then
  say "Moving ~/QueryLoL-build to ~/FogChamp-build"
  mv "$OLD_WORK" "$WORK"
  rm -rf "$WORK/target" "$WORK/source"
fi
mkdir -p "$WORK"
cd "$WORK"

# Rust, kept inside the work folder.
export RUSTUP_HOME="$WORK/rustup" CARGO_HOME="$WORK/cargo"
export PATH="$CARGO_HOME/bin:$PATH"
if [ ! -x "$CARGO_HOME/bin/cargo" ]; then
  say "Downloading Rust"
  curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o rustup-init.sh
  sh rustup-init.sh -y --no-modify-path --profile minimal --default-toolchain stable
fi

# Node 22, also inside the work folder, checked against its published checksum.
if [ ! -x "$WORK/node/bin/node" ]; then
  say "Downloading Node"
  NODE_URL="https://nodejs.org/dist/latest-v22.x"
  curl -fsSL "$NODE_URL/SHASUMS256.txt" -o node-sums.txt
  NODE_FILE="$(awk '/darwin-arm64\.tar\.gz$/ {print $2}' node-sums.txt)"
  curl -fL "$NODE_URL/$NODE_FILE" -o "$NODE_FILE"
  grep " $NODE_FILE\$" node-sums.txt | shasum -a 256 -c -
  rm -rf node node-new && mkdir node-new
  tar xzf "$NODE_FILE" -C node-new --strip-components 1
  mv node-new node
  rm -f "$NODE_FILE"
fi
export PATH="$WORK/node/bin:$PATH"

say "Downloading the newest FogChamp code"
curl -fL "https://github.com/$REPO/archive/refs/heads/main.tar.gz" -o source.tar.gz
rm -rf source && mkdir source
tar xzf source.tar.gz -C source --strip-components 1
cd source
VERSION="$(node -p 'require("./package.json").version')"
NAME="$(node -p 'require("./src-tauri/tauri.conf.json").productName')"
PNPM="$(node -p 'require("./package.json").packageManager.split("+")[0]')"

# Compiled parts are kept between runs, outside the source that is replaced.
export CARGO_TARGET_DIR="$WORK/target"

say "Building $NAME $VERSION (the first time can take 5-15 minutes)"
npx -y "$PNPM" install --frozen-lockfile
npx -y "$PNPM" tauri build --bundles app

APP="$CARGO_TARGET_DIR/release/bundle/macos/$NAME.app"
[ -d "$APP" ] || stop "the build finished, but $NAME.app is missing."

# Signs it for this Mac only; no Apple account needed.
codesign --force --deep --sign - "$APP"

say "Done: $NAME $VERSION"
echo "Quit $NAME first if an older version is running."
echo "Drag $NAME from the window that opens into Applications."
if [ -d "/Applications/QueryLoL.app" ]; then
  echo
  echo "QueryLoL is now called $NAME. Quit QueryLoL, then open $NAME: it takes over"
  echo "your settings and recordings. After that you can delete QueryLoL."
fi
echo "macOS asks again for Accessibility (TAB overlay) and Screen Recording."
open -R "$APP"
