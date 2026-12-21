#!/usr/bin/env bash
# Fails unless the app inside a .dmg is built for Apple Silicon only and its
# code signature is valid, resources included. macOS only.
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

# Trace the command, so the log shows what was checked.
set -x
codesign --verify --deep --strict --verbose=2 "$app"
