#!/usr/bin/env bash
# The real Microsoft Japanese IME against the target editor, with real key
# presses, through jethaForge's tools/ui-harness (Test-Ime.ps1).
#
#   crates/housecat-slint/checks/ime-check.sh <housecat-slint.exe> <database> <ui-harness dir> [report]
#
# The database must hold at least one project with a file (project 0 is
# opened). Use a scratch database: the check types into a segment.
#
# Real keys go to the foreground window. Only one harness run may be active on
# the machine, so this takes the shared lock directory first and always
# releases it. The desktop must be unlocked.
set -euo pipefail

exe="${1:?path to housecat-slint.exe}"
database="${2:?path to a scratch database}"
harness="${3:?path to jethaForge tools/ui-harness}"
report="${4:-ime-report.txt}"
lock="${HOUSECAT_UI_HARNESS_LOCK:-/d/build/ui-harness.lock}"

tries=0
until mkdir "$lock" 2>/dev/null; do
  tries=$((tries + 1))
  if [ "$tries" -gt 20 ]; then
    echo "ui-harness lock is held: $(cat "$lock/holder.txt" 2>/dev/null || echo unknown)" >&2
    exit 3
  fi
  sleep 30
done
trap 'rm -rf "$lock"' EXIT
echo "housecat $(date -u +%FT%TZ)" > "$lock/holder.txt"

PSModulePath= powershell -NoProfile -ExecutionPolicy Bypass \
  -File "$(cygpath -w "$harness/Test-Ime.ps1")" \
  -Exe "$(cygpath -w "$exe")" \
  -Arguments "--db $(cygpath -w "$database") --open-project 0" \
  -EditName 'Target text' \
  -ComposingLike 'IME composing*' \
  -ReportPath "$(cygpath -w "$report")"
