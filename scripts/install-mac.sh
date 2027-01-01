#!/bin/bash
# Installs the app that `pnpm tauri build` made on this Mac, signed with the user's own certificate.
# macOS remembers a permission by the signature. Each ad-hoc build has another one, so it would ask for the
# Desktop folder, the keychain and the microphone again after every update.
# It never moves an app that runs: macOS then knows that one by its new place, and asks in that name.
# usage: scripts/install-mac.sh [folder, /Applications by default]
set -euo pipefail

waits=""
if [ "${1:-}" = --waits ]; then waits=yes; shift; fi
folder="${1:-/Applications}"
app="$folder/KrakenCode.app"
next="$folder/.KrakenCode-next.app"
before="$folder/.KrakenCode-before.app"
log="$HOME/Library/Logs/KrakenCode-install.log"

runs() { pgrep -f "^$app/Contents/MacOS/" >/dev/null; }

swap() {
  # It can stay open for long. What is ready waits for it.
  while runs; do sleep 1; done
  rm -rf "$before"
  if [ -e "$app" ]; then mv "$app" "$before"; fi
  if ! mv "$next" "$app"; then
    echo "The new app could not be put into $folder. The earlier one is back." >&2
    if [ -e "$before" ]; then mv "$before" "$app"; fi
    exit 1
  fi
  rm -rf "$before"
  echo "Installed $(defaults read "$app/Contents/Info" CFBundleShortVersionString)."
  if [ "$folder" = /Applications ]; then open "$app"; fi
}

if [ -n "$waits" ]; then
  swap
  exit
fi

built="$(cd "$(dirname "$0")/.." && pwd)/src-tauri/target/release/bundle/macos/KrakenCode.app"
if [ ! -d "$built" ]; then
  echo "There is no build yet. Run: pnpm tauri build" >&2
  exit 1
fi
codesign --verify --deep --strict "$built"
certificate="$(security find-identity -v -p codesigning | awk '/Apple Development/ { print $2; exit }')"
if [ -z "$certificate" ]; then
  echo "This Mac has no “Apple Development” certificate. Sign in to Xcode with an Apple account to get one." >&2
  exit 1
fi

# An earlier build that still waits is out of date now.
pkill -f "install-mac.sh --waits $folder\$" || true
rm -rf "$next"
ditto "$built" "$next"
codesign -f -s "$certificate" -o runtime --preserve-metadata=entitlements,identifier --timestamp=none "$next"
codesign --verify --deep --strict "$next"

if runs; then
  # The app ends what it started when it quits, also by a mark in the environment. So this gets a session of its own.
  /usr/bin/env -i HOME="$HOME" PATH=/usr/bin:/bin:/usr/sbin:/sbin \
    /usr/bin/perl -MPOSIX -e 'fork and exit; POSIX::setsid(); exec @ARGV or die $!' \
    /bin/bash "$(cd "$(dirname "$0")" && pwd)/install-mac.sh" --waits "$folder" >"$log" 2>&1 </dev/null
  echo "Ready. Quit KrakenCode, and the new one opens by itself. What happens then is in $log"
else
  swap
fi
