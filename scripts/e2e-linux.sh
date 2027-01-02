#!/usr/bin/env bash
# Runs the end-to-end tests in a Linux container, from a Mac with OrbStack
# (or any machine with Docker). The image, e2e/Dockerfile, has the toolchain
# of CI's end-to-end job.
#
#   scripts/e2e-linux.sh               build the app with the e2e feature, run the tests,
#                                      several files at once
#   scripts/e2e-linux.sh --repeat N PATTERN
#                                      run the tests whose names match PATTERN (a
#                                      regular expression) N times, to find flaky
#                                      ones, several runs at once
#   scripts/e2e-linux.sh --ci [ARGS]   run scripts/ci.sh instead, with ARGS (e.g. --no-e2e)
#   scripts/e2e-linux.sh --clean       delete this checkout's build volume, and those
#                                      of checkouts that no longer exist
#
# Each test file, or each run with --repeat, has a container and two CPUs of its
# own. As many go at once as there are free pairs of CPUs.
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
  -h|--help) sed -n '2,22p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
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
  ' "$mode" "$@"

if [ "$mode" = ci ]; then exit 0; fi

# --- run the tests ---
# A job is a test file, or with --repeat the number of a run. Each gets a
# container of its own, so that jobs at the same time share no clipboard, ports,
# processes or WebKit storage, only the build, read-only. Two CPUs each, as a
# busy CI runner may leave: races show up sooner.
start=$SECONDS
pairs=$(($(docker info --format '{{.NCPU}}') / 2))
[ "$pairs" -ge 1 ] || pairs=1

logs=$(mktemp -d)
if [ "$mode" = repeat ]; then
  what=runs
  jobs=$(seq "$1")
  rm -rf "$shots/repeat-failures"
  options+=(-e E2E_SCREENSHOTS=/tmp/screenshots -e E2E_TEST="$2")
else
  what=files
  # The longest first, so that none is left to run on its own at the end.
  jobs=$(docker run --rm -v "$work:/work:ro" "$image" node /work/scripts/e2e-shards.mjs queue)
  options+=(-e E2E_SCREENSHOTS=/screenshots)
fi
count=$(wc -l <<<"$jobs" | tr -d ' ')

# A job holds the lock of its pair of CPUs until its container ends. The locks
# are in a volume that all checkouts share, so that several worktrees can run
# tests at once without slowing down each other's.
# shellcheck disable=SC2016 # expanded in the container
in_container='
  while :; do
    for pair in $(shuf -i "0-$((PAIRS - 1))"); do
      exec 9>"/cpus/$pair"
      if flock -n 9; then break 2; fi
    done
    sleep 1
  done
  if [ "$MODE" = e2e ]; then export E2E_FILE=tests/$0; fi
  status=0
  taskset -c "$((2 * pair)),$((2 * pair + 1))" npm --prefix e2e test || status=$?
  if [ "$MODE" = repeat ] && [ "$status" != 0 ] && [ -d "$E2E_SCREENSHOTS" ]; then
    mkdir -p /screenshots/repeat-failures
    cp -r "$E2E_SCREENSHOTS" "/screenshots/repeat-failures/run-$0"
  fi
  exit "$status"
'

# One job, named by its last argument. 255 has xargs start no more jobs.
# shellcheck disable=SC2016 # expanded by the inner bash
one_job='
  logs=$0 job=${!#}
  log=$logs/$job.log
  name=$job
  if [ "$MODE" = repeat ]; then name="run $job"; fi
  if docker run "$@" </dev/null >"$log" 2>&1; then
    if [ "$MODE" = repeat ]; then
      # Node also ticks off each file in which no test matched.
      matched=$(grep "^✔ " "$log" | grep -vE "\.test\.js \([0-9.]+ms\)$" || true)
      if [ -z "$matched" ]; then touch "$logs/no-match"; exit 255; fi
      # Once, so that a pattern which matches too much shows early.
      if mkdir "$logs/listed" 2>/dev/null; then printf "Each run has these tests:\n%s\n" "$matched"; fi
    fi
    touch "$logs/$job.passed"
    echo "$name: passed"
  else
    echo "$name: FAILED ($log)"
  fi'

label_job=polarized-e2e.job
runner=
stop_jobs() {
  trap - INT TERM
  [ -z "$runner" ] || kill "$runner" 2>/dev/null || true
  docker ps -q --filter "label=$label_job=$logs" | xargs docker kill >/dev/null 2>&1 || true
  exit 130
}
trap stop_jobs INT TERM

echo "$count $what, up to $pairs at once; logs in $logs"
# In the background, as bash only runs a trap once the command in front ends.
MODE=$mode xargs -P "$pairs" -n 1 bash -c "$one_job" "$logs" \
  "${options[@]}" \
  --label "$label_job=$logs" \
  -v "$work:/work:ro" \
  -v polarized-e2e-cpus:/cpus \
  -e MODE="$mode" \
  -e PAIRS="$pairs" \
  "$image" bash -euo pipefail -c "$in_container" <<<"$jobs" &
runner=$!
wait "$runner" || true
trap - INT TERM

if [ -e "$logs/no-match" ]; then
  echo "No test ran that matches $2" >&2; exit 2
fi

# The whole suite's tests, as if it had run in one go: the files that failed
# come last, and the totals of all files replace each file's own.
if [ "$mode" = e2e ]; then
  for job in $jobs; do
    if [ -e "$logs/$job.passed" ]; then
      printf '\n==> %s\n' "$job"
      grep -v '^ℹ ' "$logs/$job.log" || true
    fi
  done
fi
failed=0
for job in $jobs; do
  if [ ! -e "$logs/$job.passed" ]; then
    failed=$((failed + 1))
    printf '\n==> %s\n' "$([ "$mode" = e2e ] || echo "run ")$job"
    if [ "$mode" = repeat ]; then cat "$logs/$job.log" 2>/dev/null || echo "never ran"
    elif [ -e "$logs/$job.log" ]; then grep -v '^ℹ ' "$logs/$job.log" || true
    else echo "never ran"; fi
  fi
done
if [ "$mode" = e2e ]; then
  echo
  for total in tests pass fail cancelled skipped todo; do
    cat "$logs"/*.log | awk -v total="$total" '$1 == "ℹ" && $2 == total { n += $3 } END { print "ℹ " total " " n + 0 }'
  done
fi
echo "$failed of $count $what failed, in $(((SECONDS - start) / 60))m$(((SECONDS - start) % 60))s"
if [ "$failed" != 0 ]; then
  echo "Logs: $logs"
  if [ "$mode" = repeat ]; then echo "Screenshots: $shots/repeat-failures"; else echo "Screenshots: $shots"; fi
  exit 1
fi
rm -r "$logs"
