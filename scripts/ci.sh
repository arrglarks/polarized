#!/usr/bin/env bash
# Runs the Linux jobs of .github/workflows/ci.yml on this machine, in the
# same order: the `check` job, then the `end-to-end` jobs' tests in one go.
#
#   scripts/ci.sh            both jobs
#   scripts/ci.sh --no-e2e   the check job only
#
# It does not install system libraries: it stops with a message if
# something CI installs is missing here. macOS and Windows aren't covered.
set -euo pipefail

cd "$(dirname "$0")/.."

e2e=1
for arg in "$@"; do
  case "$arg" in
    --no-e2e) e2e=0 ;;
    -h|--help) sed -n '2,9p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) echo "ci.sh: unknown option $arg (try --help)" >&2; exit 2 ;;
  esac
done

export CARGO_TERM_COLOR=always

step() { printf '\n\033[1;34m==> %s\033[0m\n' "$*"; }
need() {
  command -v "$1" >/dev/null 2>&1 || { echo "ci.sh: $1 not found. $2" >&2; exit 1; }
}

need cargo "Install Rust: https://rustup.rs"
need npm "Install Node 24 with npm."
for lib in webkit2gtk-4.1 alsa; do
  pkg-config --exists "$lib" 2>/dev/null ||
    { echo "ci.sh: $lib not found. Install the system libraries (see README)." >&2; exit 1; }
done
if [ "$e2e" = 1 ]; then
  need xvfb-run "Install xvfb, or run with --no-e2e."
  need WebKitWebDriver "Install webkitgtk-webdriver, or run with --no-e2e."
  need tauri-driver "Run: cargo install tauri-driver --version 2.1.0 --locked"
fi

start=$SECONDS

# --- check job ---
step "npm ci (ui)";            npm ci --prefix crates/app/ui
step "svelte-check";           npm --prefix crates/app/ui run check
step "UI tests";               npm --prefix crates/app/ui test
step "Script tests";           node --test scripts/flaky-tests.test.mjs scripts/e2e-shards.test.mjs scripts/clean-local-log.test.mjs scripts/announce-release.test.mjs
step "cargo fmt";              cargo fmt --all --check
step "cargo clippy";           cargo clippy --workspace --all-targets -- -D warnings
# Includes polarized-app's `bindings` test, which fails when the committed
# ui/src/lib/bindings.ts is out of date.
step "cargo test";             cargo test --workspace
step "Build the app";          (cd crates/app && npm --prefix ui exec -- tauri build --debug --no-bundle)

# --- end-to-end job ---
if [ "$e2e" = 1 ]; then
  step "Lint the e2e seam";    cargo clippy -p polarized-app --all-targets --features e2e -- -D warnings
  step "npm ci (e2e)";         npm ci --prefix e2e
  step "Build the app with the e2e feature, and the test helpers"
  npm --prefix e2e run build
  step "End-to-end tests";     npm --prefix e2e test
fi

printf '\n\033[1;32mCI passed\033[0m in %dm%02ds\n' $(((SECONDS - start) / 60)) $(((SECONDS - start) % 60))
