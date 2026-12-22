#!/usr/bin/env bash
# Reads `objdump -T` output on stdin and fails if any symbol needs a glibc
# newer than MAX; otherwise prints the newest version needed. Release builds
# of polarized-headless must run on Ubuntu 22.04's glibc 2.35.
#
#   objdump -T target/release/polarized-headless | scripts/check-glibc.sh 2.35
#
# Used by .github/workflows/release.yml; tested by check-glibc.test.sh.
set -euo pipefail

if [ $# -ne 1 ]; then
  echo "usage: objdump -T BINARY | $0 MAX" >&2
  exit 2
fi
max=$1

# Numeric sort on each dot-separated part, so 2.10 is newer than 2.9.
newest=$( { grep -o 'GLIBC_[0-9][0-9.]*' || true; } | sed 's/^GLIBC_//' \
  | sort -u -t. -k1,1n -k2,2n -k3,3n | tail -n 1)
if [ -z "$newest" ]; then
  echo "check-glibc: no GLIBC_ symbols in the input; is it objdump -T of a dynamic binary?" >&2
  exit 1
fi

highest=$(printf '%s\n%s\n' "$newest" "$max" | sort -t. -k1,1n -k2,2n -k3,3n | tail -n 1)
if [ "$highest" != "$max" ]; then
  echo "check-glibc: the binary needs GLIBC_$newest, newer than $max" >&2
  exit 1
fi
echo "GLIBC_$newest"
