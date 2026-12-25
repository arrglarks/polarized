#!/usr/bin/env bash
# Runs Rust tests many times over, several copies at once, to find flaky ones.
#
#   scripts/repeat-test.sh [--runs N] [--at-once N] CARGO-TEST-ARGS...
#
#   scripts/repeat-test.sh -p polarized-runtime --test it gate::part_of_a_test_name
#
# 20 runs by default, as many at once as the machine has CPUs, so that it is
# as busy as a CI runner. Prints the end of each failed run's output and keeps
# the full logs. Exits with 1 if any run failed.
set -euo pipefail

runs=20
at_once=$(getconf _NPROCESSORS_ONLN)
while [ $# -gt 0 ]; do
  case "$1" in
    --runs) runs=${2:-}; shift 2 || true ;;
    --at-once) at_once=${2:-}; shift 2 || true ;;
    -h|--help) sed -n '2,10p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) break ;;
  esac
done
for n in "$runs" "$at_once"; do
  [[ "$n" =~ ^[1-9][0-9]*$ ]] || { echo "repeat-test.sh: --runs and --at-once need a number above 0" >&2; exit 2; }
done
[ $# -gt 0 ] || { echo "repeat-test.sh: say which tests to run (try --help)" >&2; exit 2; }

cargo test --no-run "$@"

logs=$(mktemp -d)
# xargs puts the run's number last, after cargo's arguments.
# shellcheck disable=SC2016 # expanded by the inner bash
seq "$runs" | xargs -P "$at_once" -n 1 bash -c '
  logs=$0 run=${!#}
  set -- "${@:1:$#-1}"
  if cargo test "$@" >"$logs/$run.log" 2>&1; then
    echo "run $run: passed"
  else
    touch "$logs/$run.failed"
    echo "run $run: FAILED"
  fi' "$logs" "$@"

failed=$(find "$logs" -name '*.failed' | wc -l | tr -d ' ')
if [ "$failed" = 0 ]; then
  if ! grep -qE '^test result: ok\. [1-9]' "$logs/1.log"; then
    echo "repeat-test.sh: no test matched" >&2
    exit 2
  fi
  rm -r "$logs"
else
  for mark in "$logs"/*.failed; do
    printf '\n==> %s\n' "${mark%.failed}.log"
    tail -n 30 "${mark%.failed}.log"
  done
  printf '\nLogs: %s\n' "$logs"
fi
echo "$failed of $runs runs failed"
[ "$failed" = 0 ]
