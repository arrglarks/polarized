#!/usr/bin/env bash
# Tests scripts/check-glibc.sh against `objdump -T` output.
#
#   scripts/check-glibc.test.sh
set -euo pipefail

script="$(cd "$(dirname "$0")" && pwd)/check-glibc.sh"
failures=0

# Lines in the shape `objdump -T` prints them.
symbols() {
  local v
  for v in "$@"; do
    printf '0000000000000000      DF *UND*\t0000000000000000 (GLIBC_%s) sym_%s\n' "$v" "$v"
  done
  printf '0000000000000000  w   D  *UND*\t0000000000000000  Base        __gmon_start__\n'
}

# expect NAME STATUS STDOUT STDERR_SUBSTRING MAX -- VERSIONS...
expect() {
  local name=$1 want_status=$2 want_out=$3 want_err=$4 max=$5
  shift 6
  local out status=0 err
  err=$(mktemp)
  out=$(symbols "$@" | "$script" "$max" 2>"$err") || status=$?
  if [ "$status" != "$want_status" ] || [ "$out" != "$want_out" ] \
    || { [ -n "$want_err" ] && ! grep -qF -- "$want_err" "$err"; }; then
    echo "FAIL: $name"
    echo "  status: $status (want $want_status), stdout: $out (want $want_out)"
    echo "  stderr: $(cat "$err") (want to contain: $want_err)"
    failures=$((failures + 1))
  else
    echo "ok: $name"
  fi
  rm -f "$err"
}

expect "the newest version is printed when it is within the limit" \
  0 "GLIBC_2.34" "" 2.35 -- 2.2.5 2.34 2.17 2.3.4
expect "the limit itself is allowed" \
  0 "GLIBC_2.35" "" 2.35 -- 2.35 2.9
expect "versions compare numerically, not as text" \
  0 "GLIBC_2.10" "" 2.35 -- 2.9 2.10 2.2.5
expect "a newer version fails, naming it and the limit" \
  1 "" "needs GLIBC_2.38, newer than 2.35" 2.35 -- 2.17 2.38 2.34
expect "no glibc symbols at all fails" \
  1 "" "no GLIBC_ symbols" 2.35 --

if [ "$failures" -gt 0 ]; then
  echo "$failures test(s) failed"
  exit 1
fi
echo "all passed"
