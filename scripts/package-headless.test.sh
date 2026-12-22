#!/usr/bin/env bash
# Tests scripts/package-headless.sh against a fixture workspace and a fake
# binary.
#
#   scripts/package-headless.test.sh
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/package-headless.sh"
failures=0
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}
ok() { echo "ok: $1"; }

# A throwaway workspace with the files the tarball takes, and the script
# copied into its scripts/ directory.
ws=$tmp/ws
mkdir -p "$ws/scripts" "$ws/crates/headless/systemd"
cp "$script" "$ws/scripts/"
echo "MIT license text" >"$ws/LICENSE"
echo "third-party notices text" >"$ws/THIRD_PARTY_NOTICES"
echo "[Unit] fixture" >"$ws/crates/headless/systemd/polarized-headless.service"
cat >"$ws/README.md" <<'EOF'
# Polarized

## Installation

Desktop app things.

## Running an always-on member

Box intro.

### Run it as a service

Copy the unit.

## Crate layout

Not for the box.
EOF

# A fake polarized-headless that reports the given version.
fake_binary() {
  local path=$1 version=$2
  printf '#!/bin/sh\n[ "$1" = --version ] && echo "polarized-headless %s"\n' "$version" >"$path"
  chmod +x "$path"
}

# --- a matching binary is packed into one top-level directory ---
fake_binary "$tmp/good" 1.2.3
out=$tmp/out
name="a matching binary gives polarized-headless-<version>-linux-<arch>.tar.gz"
if tarball=$("$ws/scripts/package-headless.sh" 1.2.3 aarch64 "$tmp/good" "$out" 2>"$tmp/err"); then
  if [ "$tarball" = "$out/polarized-headless-1.2.3-linux-aarch64.tar.gz" ] && [ -f "$tarball" ]; then
    ok "$name"
  else
    fail "$name (printed '$tarball')"
  fi
else
  fail "$name (exit $?: $(cat "$tmp/err"))"
fi

dir=polarized-headless-1.2.3-linux-aarch64
listing=$(tar -tzf "$out/$dir.tar.gz" 2>/dev/null | sed 's:/$::' | sort || true)
want=$(printf '%s\n' "$dir" "$dir/LICENSE" "$dir/README.md" "$dir/THIRD_PARTY_NOTICES" \
  "$dir/polarized-headless" "$dir/polarized-headless.service" | sort)
name="the tarball holds one directory with the binary, unit, README and notices"
[ "$listing" = "$want" ] && ok "$name" || fail "$name (got: $listing)"

mkdir "$tmp/unpacked"
tar -xzf "$out/$dir.tar.gz" -C "$tmp/unpacked" 2>/dev/null || true
u=$tmp/unpacked/$dir

name="the binary stays executable"
[ -x "$u/polarized-headless" ] && ok "$name" || fail "$name"

name="the unit and notices are copied unchanged"
if cmp -s "$u/LICENSE" "$ws/LICENSE" && cmp -s "$u/THIRD_PARTY_NOTICES" "$ws/THIRD_PARTY_NOTICES" \
  && cmp -s "$u/polarized-headless.service" "$ws/crates/headless/systemd/polarized-headless.service"; then
  ok "$name"
else
  fail "$name"
fi

name="the README is the always-on member section, without the rest of the README"
if grep -q "^## Running an always-on member" "$u/README.md" && grep -q "Copy the unit." "$u/README.md" \
  && ! grep -q "Desktop app things" "$u/README.md" && ! grep -q "Not for the box" "$u/README.md"; then
  ok "$name"
else
  fail "$name ($(cat "$u/README.md" 2>/dev/null))"
fi

name="the README names the version and links to the full README"
if grep -q "1.2.3" "$u/README.md" && grep -q "https://github.com/arrglarks/polarized" "$u/README.md"; then
  ok "$name"
else
  fail "$name"
fi

# --- refusals ---
fake_binary "$tmp/stale" 1.2.2
name="a binary reporting another version is refused, naming both"
if "$ws/scripts/package-headless.sh" 1.2.3 x86_64 "$tmp/stale" "$tmp/out2" >/dev/null 2>"$tmp/err"; then
  fail "$name (succeeded)"
elif grep -qF "polarized-headless 1.2.2" "$tmp/err" && grep -qF "1.2.3" "$tmp/err" \
  && [ ! -e "$tmp/out2/polarized-headless-1.2.3-linux-x86_64.tar.gz" ]; then
  ok "$name"
else
  fail "$name (stderr: $(cat "$tmp/err"))"
fi

name="an unknown architecture is refused"
if "$ws/scripts/package-headless.sh" 1.2.3 arm64 "$tmp/good" "$tmp/out3" >/dev/null 2>"$tmp/err"; then
  fail "$name (succeeded)"
elif grep -qF "arm64" "$tmp/err"; then
  ok "$name"
else
  fail "$name (stderr: $(cat "$tmp/err"))"
fi

sed -i.bak '/^## Running an always-on member/,/^## Crate layout/d' "$ws/README.md"
name="a README without the always-on member section is refused"
if "$ws/scripts/package-headless.sh" 1.2.3 x86_64 "$tmp/good" "$tmp/out4" >/dev/null 2>"$tmp/err"; then
  fail "$name (succeeded)"
elif grep -qF "Running an always-on member" "$tmp/err"; then
  ok "$name"
else
  fail "$name (stderr: $(cat "$tmp/err"))"
fi

if [ "$failures" -gt 0 ]; then
  echo "$failures test(s) failed"
  exit 1
fi
echo "all passed"
