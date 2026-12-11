#!/usr/bin/env bash
# Tests scripts/release-version.sh against fixture workspaces.
#
#   scripts/release-version.test.sh
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/release-version.sh"
failures=0

# A throwaway workspace whose root Cargo.toml has the given version, with
# the script copied into its scripts/ directory.
fixture() {
  local dir
  dir=$(mktemp -d)
  mkdir "$dir/scripts"
  cp "$script" "$dir/scripts/"
  cat >"$dir/Cargo.toml" <<EOF
[workspace]
members = ["crates/*"]

[workspace.package]
version = "$1"
edition = "2024"

[workspace.dependencies]
serde = { version = "1.0.200" }
EOF
  echo "$dir"
}

# expect NAME STATUS STDOUT STDERR_SUBSTRING -- COMMAND...
# An empty STDERR_SUBSTRING means stderr must be empty.
expect() {
  local name=$1 want_status=$2 want_out=$3 want_err=$4
  shift 5
  local out err status=0
  err=$(mktemp)
  out=$("$@" 2>"$err") || status=$?
  local err_ok=1
  if [ -z "$want_err" ]; then
    [ -s "$err" ] && err_ok=0
  else
    grep -qF -- "$want_err" "$err" || err_ok=0
  fi
  if [ "$status" != "$want_status" ] || [ "$out" != "$want_out" ] || [ "$err_ok" = 0 ]; then
    echo "FAIL: $name"
    echo "  status: $status (want $want_status)"
    echo "  stdout: $out (want $want_out)"
    echo "  stderr: $(cat "$err") (want to contain: $want_err)"
    failures=$((failures + 1))
  else
    echo "ok: $name"
  fi
  rm -f "$err"
}

ws=$(fixture 1.2.3)

expect "a tag matching the workspace version prints the version" \
  0 "1.2.3" "" -- "$ws/scripts/release-version.sh" v1.2.3

expect "no tag uses the workspace version" \
  0 "1.2.3" "" -- "$ws/scripts/release-version.sh"

expect "a tag with a different version fails, naming both versions" \
  1 "" "tag v1.2.4 is version 1.2.4, but workspace.package.version is 1.2.3" \
  -- "$ws/scripts/release-version.sh" v1.2.4

expect "a tag without the leading v fails" \
  1 "" "tag 1.2.3 does not start with v" \
  -- "$ws/scripts/release-version.sh" 1.2.3

ws_pre=$(fixture 1.2.3-rc.1)
expect "a pre-release version matches its tag" \
  0 "1.2.3-rc.1" "" -- "$ws_pre/scripts/release-version.sh" v1.2.3-rc.1

ws_none=$(fixture 1.2.3)
sed -i '/^version = "1.2.3"$/d' "$ws_none/Cargo.toml"
expect "a workspace without a version fails" \
  1 "" "no version in [workspace.package]" \
  -- "$ws_none/scripts/release-version.sh" v1.2.3

rm -rf "$ws" "$ws_pre" "$ws_none"

if [ "$failures" -gt 0 ]; then
  echo "$failures test(s) failed"
  exit 1
fi
echo "all passed"
