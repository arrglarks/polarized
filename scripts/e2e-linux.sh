#!/usr/bin/env bash
# Runs the end-to-end tests in a Linux container, from a Mac with OrbStack
# (or any machine with Docker). The image, e2e/Dockerfile, has the toolchain
# of CI's end-to-end job.
#
#   scripts/e2e-linux.sh               build the app with the e2e feature, run the tests
#   scripts/e2e-linux.sh --repeat N PATTERN
#                                      run the tests whose names match PATTERN (a
#                                      regular expression) N times, to find flaky
#                                      ones: each run on two CPUs of its own, as
#                                      many at once as there are free pairs
#   scripts/e2e-linux.sh --ci [ARGS]   run scripts/ci.sh instead, with ARGS (e.g. --no-e2e)
#   scripts/e2e-linux.sh --clean       delete this checkout's build volume, and those
#                                      of checkouts that no longer exist
#
# The checkout is mounted read-only and copied into a Docker volume, so the
# host's target/ and node_modules are never touched. Screenshots go to
# e2e/screenshots/ (or $E2E_SCREENSHOTS), and with --repeat only a failed run's,
# to repeat-failures/run-N/ in there. Exits with the tests' status.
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
  -h|--help) sed -n '2,19p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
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

# Only what's named here crosses over: the host's environment (such as
# RUSTC_WRAPPER=sccache) stays out. WebKit's bubblewrap sandbox can't create
# namespaces in a container, and Docker's default 64 MB /dev/shm is small
# for WebKit.
options=(
  --rm --init
  -v polarized-e2e-npm:/root/.npm
  -v "$shots:/screenshots"
  -e CARGO_TARGET_DIR=/work/target
  -e WEBKIT_DISABLE_SANDBOX_THIS_IS_DANGEROUS=1
  --shm-size=1g
  -w /work
)

tty=()
if [ -t 0 ] && [ -t 1 ]; then tty=(-it); fi

# shellcheck disable=SC2016 # expanded in the container
docker run "${options[@]}" ${tty[@]+"${tty[@]}"} \
  -v "$repo:/src:ro" \
  -v "$work:/work" \
  -v polarized-e2e-cargo-registry:/usr/local/cargo/registry \
  -v polarized-e2e-cargo-git:/usr/local/cargo/git \
  -e E2E_SCREENSHOTS=/screenshots \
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
    if [ "$0" = repeat ]; then exit; fi
    exec npm --prefix e2e test
  ' "$mode" "$@"

if [ "$mode" != repeat ]; then exit 0; fi

# --- repeat ---
# Each run gets a container of its own, so that runs at the same time share no
# clipboard, ports, processes or WebKit storage, only the build, read-only.
# Two CPUs each, as a busy CI runner may leave: races show up sooner.
runs=$1
pairs=$(($(docker info --format '{{.NCPU}}') / 2))
[ "$pairs" -ge 1 ] || pairs=1

logs=$(mktemp -d)
rm -rf "$shots/repeat-failures"

# A run holds the lock of its pair of CPUs until its container ends. The locks
# are in a volume that all checkouts share, so that several worktrees can
# repeat tests at once without slowing down each other's runs.
# shellcheck disable=SC2016 # expanded in the container
in_container='
  while :; do
    for pair in $(shuf -i "0-$(($1 - 1))"); do
      exec 9>"/cpus/$pair"
      if flock -n 9; then break 2; fi
    done
    sleep 1
  done
  status=0
  taskset -c "$((2 * pair)),$((2 * pair + 1))" npm --prefix e2e test || status=$?
  if [ "$status" != 0 ] && [ -d "$E2E_SCREENSHOTS" ]; then
    mkdir -p /screenshots/repeat-failures
    cp -r "$E2E_SCREENSHOTS" "/screenshots/repeat-failures/run-$0"
  fi
  exit "$status"
'

# One run, numbered by its last argument. 255 has xargs start no more runs.
# shellcheck disable=SC2016 # expanded by the inner bash
one_run='
  logs=$0 run=${!#}
  log=$logs/$run.log
  if docker run "${@:1:$#-1}" "$run" "$PAIRS" </dev/null >"$log" 2>&1; then
    # Node also ticks off each file in which no test matched.
    matched=$(grep "^✔ " "$log" | grep -vE "\.test\.js \([0-9.]+ms\)$" || true)
    if [ -z "$matched" ]; then touch "$logs/no-match"; exit 255; fi
    # Once, so that a pattern which matches too much shows early.
    if mkdir "$logs/listed" 2>/dev/null; then printf "Each run has these tests:\n%s\n" "$matched"; fi
    touch "$logs/$run.passed"
    echo "run $run: passed"
  else
    echo "run $run: FAILED ($log)"
  fi'

label_run=polarized-e2e.repeat
runner=
stop_runs() {
  trap - INT TERM
  [ -z "$runner" ] || kill "$runner" 2>/dev/null || true
  docker ps -q --filter "label=$label_run=$logs" | xargs docker kill >/dev/null 2>&1 || true
  exit 130
}
trap stop_runs INT TERM

echo "$runs runs, up to $pairs at once; logs in $logs"
# In the background, as bash only runs a trap once the command in front ends.
seq "$runs" | PAIRS=$pairs xargs -P "$pairs" -n 1 bash -c "$one_run" "$logs" \
  "${options[@]}" \
  --label "$label_run=$logs" \
  -v "$work:/work:ro" \
  -v polarized-e2e-cpus:/cpus \
  -e E2E_SCREENSHOTS=/tmp/screenshots \
  -e E2E_TEST="$2" \
  "$image" bash -euo pipefail -c "$in_container" &
runner=$!
wait "$runner" || true
trap - INT TERM

if [ -e "$logs/no-match" ]; then
  echo "No test ran that matches $2" >&2; exit 2
fi
failed=0
for run in $(seq "$runs"); do
  if [ ! -e "$logs/$run.passed" ]; then
    failed=$((failed + 1))
    printf '\n==> run %s\n' "$run"
    cat "$logs/$run.log" 2>/dev/null || echo "never ran"
  fi
done
echo "$failed of $runs runs failed"
if [ "$failed" != 0 ]; then
  echo "Logs: $logs"
  echo "Screenshots: $shots/repeat-failures"
  exit 1
fi
rm -r "$logs"
