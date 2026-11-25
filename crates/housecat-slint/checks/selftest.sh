#!/usr/bin/env bash
# The journey self-test of housecat-slint on a desktop.
#
#   crates/housecat-slint/checks/selftest.sh <housecat-slint executable> <work dir> [journey ids]
#
# It runs `housecat-slint --selftest <work dir>/run [ids]`, which drives its
# own window with injected keys against scratch data and exits 0 only if every
# journey passed. The report is <work dir>/run/report.txt, with a screenshot
# per step beside it.
#
# The run sends no real input, but it puts a window on the desktop whose
# foreground another lane's real-input check would take (and a self-test
# window that loses the foreground mid-run is a disturbed run). So it holds
# the jethaForge UI harness lock for its length, taken the way the harness
# takes it (mkdir, with holder.txt naming the holder), waiting up to ten
# minutes for it, and released on exit.
set -euo pipefail

exe="${1:?path to the housecat-slint executable}"
work="${2:?a work directory, not on B:}"
shift 2

lock="${UI_HARNESS_LOCK:-}"
if [ -z "$lock" ] && [ -d /d/build ]; then lock=/d/build/ui-harness.lock; fi
if [ -n "$lock" ]; then
  waited=0
  until mkdir "$lock" 2>/dev/null; do
    if [ "$waited" -ge 600 ]; then
      echo "selftest: the UI harness lock $lock is still held after 10 minutes; not starting" >&2
      cat "$lock/holder.txt" >&2 2>/dev/null || true
      exit 3
    fi
    [ "$waited" -eq 0 ] && echo "selftest: waiting for the UI harness lock $lock" >&2
    sleep 5
    waited=$((waited + 5))
  done
  printf 'lane: %s (housecat-slint --selftest)
pid: %s
started: %s
'     "${UI_HARNESS_LANE:-housecat}" "$(cat /proc/$$/winpid 2>/dev/null || echo $$)" "$(date -u +%Y-%m-%dT%H:%M:%SZ)" > "$lock/holder.txt"
  trap 'rm -rf "$lock"' EXIT
fi

rm -rf "$work/run"
mkdir -p "$work"
run="$work/run"
if command -v cygpath >/dev/null 2>&1; then run="$(cygpath -w "$run")"; fi
status=0
"$exe" --selftest "$run" "$@" 2>"$work/selftest.err" || status=$?
grep -h "ctrl-loss" "$work/selftest.err" >&2 || true
cat "$work/run/report.txt" 2>/dev/null || { echo "selftest: no report was written; stderr follows" >&2; tail -20 "$work/selftest.err" >&2; }
exit "$status"
