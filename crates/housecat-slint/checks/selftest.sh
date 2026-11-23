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
# The run sends no real input, so it does not take the jethaForge UI harness
# lock. It does put a window on the desktop, which would steal the foreground
# from a real-input check another lane is running, so it waits for that lock
# to be free first (up to ten minutes).
set -euo pipefail

exe="${1:?path to the housecat-slint executable}"
work="${2:?a work directory, not on B:}"
shift 2

lock=""
if [ -d /d/build ]; then lock=/d/build/ui-harness.lock; fi
if [ -n "$lock" ]; then
  waited=0
  while [ -e "$lock" ]; do
    if [ "$waited" -ge 600 ]; then
      echo "selftest: the UI harness lock $lock is still held after 10 minutes; not starting" >&2
      exit 3
    fi
    [ "$waited" -eq 0 ] && echo "selftest: waiting for the UI harness lock $lock" >&2
    sleep 5
    waited=$((waited + 5))
  done
fi

rm -rf "$work/run"
mkdir -p "$work"
run="$work/run"
if command -v cygpath >/dev/null 2>&1; then run="$(cygpath -w "$run")"; fi
status=0
"$exe" --selftest "$run" "$@" 2>"$work/selftest.err" || status=$?
cat "$work/run/report.txt" 2>/dev/null || { echo "selftest: no report was written; stderr follows" >&2; tail -20 "$work/selftest.err" >&2; }
exit "$status"
