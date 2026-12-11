#!/usr/bin/env bash
# Prints the version to release: workspace.package.version from the root
# Cargo.toml. Given a tag (v<version>), it fails unless the tag names that
# same version, so a release can't be built under the wrong version.
#
#   scripts/release-version.sh v0.1.0   check the tag, print 0.1.0
#   scripts/release-version.sh          print the version, no check
#
# Used by .github/workflows/release.yml; tested by release-version.test.sh.
set -euo pipefail

cd "$(dirname "$0")/.."

# The first `version = "..."` inside the [workspace.package] table.
version=$(awk '
  /^\[/ { in_table = ($0 == "[workspace.package]"); next }
  in_table && /^version[ \t]*=/ {
    sub(/^version[ \t]*=[ \t]*"/, ""); sub(/".*/, ""); print; exit
  }
' Cargo.toml)

if [ -z "$version" ]; then
  echo "release-version: no version in [workspace.package] in Cargo.toml" >&2
  exit 1
fi

if [ $# -gt 0 ] && [ -n "$1" ]; then
  tag=$1
  if [ "${tag#v}" = "$tag" ]; then
    echo "release-version: tag $tag does not start with v (expected v$version)" >&2
    exit 1
  fi
  if [ "${tag#v}" != "$version" ]; then
    echo "release-version: tag $tag is version ${tag#v}, but workspace.package.version is $version." >&2
    echo "Bump the version in Cargo.toml or tag v$version instead." >&2
    exit 1
  fi
fi

echo "$version"
