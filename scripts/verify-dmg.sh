#!/usr/bin/env bash
# Fails unless the app inside a .dmg is built for Apple Silicon only, links to
# no libraries but the system's, and has a valid code signature, resources
# included. macOS only.
#
#   scripts/verify-dmg.sh target/release/bundle/dmg/Polarized_*.dmg
#
# Used by .github/workflows/release.yml.
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: $0 <file.dmg>" >&2
  exit 2
fi

mount=$(mktemp -d)
trap 'hdiutil detach "$mount" -quiet || true; rmdir "$mount" || true' EXIT
hdiutil attach "$1" -nobrowse -readonly -mountpoint "$mount" -quiet

app="$mount/Polarized.app"
archs=$(lipo -archs "$app/Contents/MacOS/polarized")
if [ "$archs" != arm64 ]; then
  echo "verify-dmg: the app is built for $archs, expected arm64" >&2
  exit 1
fi

# A library from anywhere else, such as Homebrew, is missing on other Macs, and
# the hardened runtime refuses to load it even where it exists. The first line
# of otool's output is the binary's own path.
libs=$(otool -L "$app/Contents/MacOS/polarized" | tail -n +2 | awk '{ print $1 }')
foreign=$(grep -Ev '^(/usr/lib|/System/Library)/' <<<"$libs" || true)
if [ -n "$foreign" ]; then
  echo "verify-dmg: the app links to libraries that aren't part of macOS:" >&2
  echo "$foreign" >&2
  exit 1
fi

# Trace the command, so the log shows what was checked.
set -x
codesign --verify --deep --strict --verbose=2 "$app"
