#!/usr/bin/env bash
# Runs the end-to-end tests in a Linux container, from a Mac with OrbStack
# (or any machine with Docker). The image, e2e/Dockerfile, has the toolchain
# of CI's end-to-end job.
#
#   scripts/e2e-linux.sh               build the app with the e2e feature, run the tests
#   scripts/e2e-linux.sh --repeat N PATTERN
#                                      run the tests whose names match PATTERN (a
#                                      regular expression) N times on two CPUs,
#                                      to find flaky ones
#   scripts/e2e-linux.sh --ci [ARGS]   run scripts/ci.sh instead, with ARGS (e.g. --no-e2e)
#   scripts/e2e-linux.sh --clean       delete this checkout's build volume, and those
#                                      of checkouts that no longer exist
#
# The checkout is mounted read-only and copied into a Docker volume, so the
# host's target/ and node_modules are never touched. Screenshots go to
# e2e/screenshots/ (or $E2E_SCREENSHOTS). Exits with the tests' status.
set -euo pipefail

repo=$(cd "$(dirname "$0")/.." && pwd -P)

mode=e2e
case "${1:-}" in
  --ci) mode=ci; shift ;;
  --repeat)
    mode=repeat; shift
    if [ $# -ne 2 ] || ! [[ "$1" =~ ^[1-9][0-9]*$ ]] || [ -z "$2" ]; then
      echo "e2e-linux.sh: --repeat needs a count and a pattern (try --help)" >&2; exit 2
    fi ;;
  --clean) mode=clean; shift ;;
  -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
  "") ;;
  *) echo "e2e-linux.sh: unknown option $1 (try --help)" >&2; exit 2 ;;
esac
if [ "$mode" != ci ] && [ "$mode" != repeat ] && [ $# -gt 0 ]; then
  echo "e2e-linux.sh: unexpected argument $1 (try --help)" >&2; exit 2
fi

# Before the cd, so a relative path is taken from where the script was run.
shots=${E2E_SCREENSHOTS:-$repo/e2e/screenshots}
case "$shots" in /*) ;; *) shots=$PWD/$shots ;; esac
cd "$repo"

command -v docker >/dev/null 2>&1 || {
  echo "e2e-linux.sh: docker not found. On a Mac, install OrbStack (brew install orbstack, or https://orbstack.dev) and start it; elsewhere, install Docker." >&2
  exit 1
}
docker info >/dev/null 2>&1 || {
  echo "e2e-linux.sh: docker isn't running. Start OrbStack (open -a OrbStack), or your Docker daemon." >&2
  exit 1
}

image=polarized-e2e
label=polarized-e2e.checkout
# One build volume per checkout, so worktrees don't thrash each other's
# Rust builds. The caches of downloads are shared.
slug=$(basename "$repo")
slug=${slug//[^A-Za-z0-9_.-]/-}
work=polarized-e2e-work-$slug-$(printf %s "$repo" | cksum | cut -d' ' -f1)

if [ "$mode" = clean ]; then
  for volume in $(docker volume ls -q --filter "label=$label"); do
    checkout=$(docker volume inspect -f "{{ index .Labels \"$label\" }}" "$volume")
    if [ "$checkout" = "$repo" ] || [ ! -d "$checkout" ]; then
      # One a running container uses can't go: docker says so, and we carry on.
      docker volume rm "$volume" || true
    fi
  done
  exit 0
fi

# Cached unless e2e/Dockerfile changes, or a new ISO week refreshes apt and
# Rust's stable toolchain (which recompiles everything once).
docker build --build-arg "REFRESH=$(date +%G-W%V)" -t "$image" - < e2e/Dockerfile

docker volume create --label "$label=$repo" "$work" >/dev/null

mkdir -p "$shots"

tty=()
if [ -t 0 ] && [ -t 1 ]; then tty=(-it); fi

# Only what's named here crosses over: the host's environment (such as
# RUSTC_WRAPPER=sccache) stays out. WebKit's bubblewrap sandbox can't create
# namespaces in a container, and Docker's default 64 MB /dev/shm is small
# for WebKit.
# shellcheck disable=SC2016 # expanded in the container
docker run --rm --init ${tty[@]+"${tty[@]}"} \
  -v "$repo:/src:ro" \
  -v "$work:/work" \
  -v polarized-e2e-cargo-registry:/usr/local/cargo/registry \
  -v polarized-e2e-cargo-git:/usr/local/cargo/git \
  -v polarized-e2e-npm:/root/.npm \
  -v "$shots:/screenshots" \
  -e E2E_SCREENSHOTS=/screenshots \
  -e CARGO_TARGET_DIR=/work/target \
  -e WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1 \
  --shm-size=1g \
  -w /work \
  "$image" bash -euo pipefail -c '
    # Preserving mtimes keeps cargo from rebuilding unchanged code. Excluded
    # paths (.git and what the .gitignore files list) are also kept from
    # --delete, so the Linux builds and node_modules survive between runs.
    rsync -a --delete \
      --exclude=/.git --exclude=/.claude/worktrees --exclude=/target \
      --exclude=node_modules --exclude=/e2e/screenshots \
      --exclude=/crates/app/gen/schemas --exclude=/crates/app/ui/dist \
      /src/ /work/
    if [ "$0" = ci ]; then exec scripts/ci.sh "$@"; fi
    npm ci --prefix crates/app/ui
    npm ci --prefix e2e
    npm --prefix e2e run build
    if [ "$0" = repeat ]; then
      runs=$1 failed=0
      export E2E_TEST=$2
      for run in $(seq "$runs"); do
        # Two CPUs, as a busy CI runner may leave: races show up sooner.
        if taskset -c 0,1 npm --prefix e2e test >/tmp/run.log 2>&1; then
          # Node also ticks off each file in which no test matched.
          if ! grep -qP "^✔ (?!.*\.test\.js \([0-9.]+ms\)$)" /tmp/run.log; then
            echo "No test ran that matches $E2E_TEST" >&2; exit 2
          fi
          echo "run $run: passed"
        else
          failed=$((failed + 1))
          echo "run $run: FAILED"; cat /tmp/run.log
        fi
      done
      echo "$failed of $runs runs failed"
      [ "$failed" = 0 ]; exit
    fi
    exec npm --prefix e2e test
  ' "$mode" "$@"
