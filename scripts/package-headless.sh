#!/usr/bin/env bash
# Packs a release-built polarized-headless into
# OUT_DIR/polarized-headless-<version>-linux-<arch>.tar.gz and prints its
# path. The tarball holds one directory of the same name with the binary,
# the example systemd unit, a README (the README's "Running an always-on
# member" section) and the license notices the app ships. It refuses a
# binary whose --version isn't VERSION, so a tarball can't carry the wrong
# build.
#
#   scripts/package-headless.sh 0.9.1 x86_64 target/release/polarized-headless dist
#
# Used by .github/workflows/release.yml; tested by package-headless.test.sh.
set -euo pipefail

if [ $# -ne 4 ]; then
  echo "usage: $0 VERSION ARCH BINARY OUT_DIR" >&2
  exit 2
fi
version=$1 arch=$2 binary=$3 out_dir=$4

case $arch in
  x86_64 | aarch64) ;;
  *)
    echo "package-headless: unknown architecture $arch (expected x86_64 or aarch64)" >&2
    exit 1
    ;;
esac

reported=$("$binary" --version)
if [ "$reported" != "polarized-headless $version" ]; then
  echo "package-headless: $binary --version says '$reported', but the version to release is $version" >&2
  exit 1
fi

root=$(cd "$(dirname "$0")/.." && pwd)
mkdir -p "$out_dir"
out_dir=$(cd "$out_dir" && pwd)

# From the section's heading up to the next second-level heading.
section=$(awk '
  /^## / { in_section = ($0 == "## Running an always-on member") }
  in_section { print }
' "$root/README.md")
if [ -z "$section" ]; then
  echo "package-headless: README.md has no '## Running an always-on member' section" >&2
  exit 1
fi

name=polarized-headless-$version-linux-$arch
staging=$(mktemp -d)
trap 'rm -rf "$staging"' EXIT
dir=$staging/$name
mkdir "$dir"

cp "$binary" "$dir/polarized-headless"
chmod 755 "$dir/polarized-headless"
cp "$root/crates/headless/systemd/polarized-headless.service" "$dir/"
cp "$root/LICENSE" "$root/THIRD_PARTY_NOTICES" "$dir/"
{
  echo "# polarized-headless $version (Linux $arch)"
  echo
  echo "The always-on member of Polarized. This is the README's section on running"
  echo "one; paths in it are relative to the repository, where the full README is:"
  echo "https://github.com/arrglarks/polarized#running-an-always-on-member"
  echo
  echo "In this directory, \`polarized-headless\` is the binary to install as"
  echo "/usr/local/bin/polarized-headless and \`polarized-headless.service\` is the"
  echo "example systemd unit."
  echo
  printf '%s\n' "$section"
} >"$dir/README.md"

# COPYFILE_DISABLE keeps macOS tar from adding ._ metadata files.
COPYFILE_DISABLE=1 tar -czf "$out_dir/$name.tar.gz" -C "$staging" "$name"
echo "$out_dir/$name.tar.gz"
