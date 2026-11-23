#!/usr/bin/env bash
# The real Microsoft Japanese IME against the target editor, with real key
# presses, through jethaForge's tools/ui-harness (Test-Ime.ps1).
#
#   crates/housecat-slint/checks/ime-check.sh <housecat-slint.exe> <database> <ui-harness dir> [report]
#
# The database must hold at least one project with a file (project 0 is
# opened). Use a scratch database: the check types into a segment.
#
# Use the harness at jethaForge eb635f9 or later. From that commit the harness
# itself takes the machine-wide run lock (D:\build\ui-harness.lock), releases
# it on exit or failure, and checks before every key press that the app under
# test owns the foreground window. Do not create the lock here: the harness
# would then wait on its own caller. The desktop must be unlocked.
set -euo pipefail

exe="${1:?path to housecat-slint.exe}"
database="${2:?path to a scratch database}"
harness="${3:?path to jethaForge tools/ui-harness}"
report="${4:-ime-report.txt}"

UI_HARNESS_LANE=housecat PSModulePath= powershell -NoProfile -ExecutionPolicy Bypass \
  -File "$(cygpath -w "$harness/Test-Ime.ps1")" \
  -Exe "$(cygpath -w "$exe")" \
  -Arguments "--db $(cygpath -w "$database") --open-project 0" \
  -EditName 'Target text' \
  -ComposingLike 'IME composing*' \
  -ReportPath "$(cygpath -w "$report")"
