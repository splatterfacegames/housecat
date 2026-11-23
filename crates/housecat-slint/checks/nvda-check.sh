#!/usr/bin/env bash
# What a screen reader says while housecat-slint is driven from the keyboard:
# NVDA (portable, speech read from its log, nothing audible) through
# jethaForge's tools/ui-harness Test-Nvda.ps1, against a scratch project.
#
#   crates/housecat-slint/checks/nvda-check.sh <housecat-slint.exe> <housecat-headless.exe> <ui-harness dir> <work dir>
#
# The harness takes the machine-wide run lock itself and refuses to send keys
# unless the app owns the foreground window. Needs an unlocked desktop.
set -euo pipefail

slint="${1:?path to housecat-slint.exe}"
headless="${2:?path to housecat-headless.exe}"
harness="${3:?path to jethaForge tools/ui-harness}"
work="${4:?a work directory, not on B:}"
here="$(cd "$(dirname "$0")" && pwd)"

rm -rf "$work"
mkdir -p "$work/project"
printf '\xe3\x80\x8c\xe3\x81\x8a\xe3\x81\xaf\xe3\x82\x88\xe3\x81\x86\xe3\x80\x82\xe3\x80\x8d\n\xe3\x83\x96\xe3\x83\xaa\xe3\x83\x83\xe3\x82\xb8\xe3\x81\xaf\xe9\x9d\x99\xe3\x81\x8b\xe3\x81\xa0\xe3\x81\xa3\xe3\x81\x9f\xe3\x80\x82\nHalcyon\xe5\x8f\xb7\xe3\x81\xaf\xe5\xa4\x9c\xe6\x98\x8e\xe3\x81\x91\xe5\x89\x8d\xe3\x81\xab\xe5\x87\xba\xe8\x88\xaa\xe3\x81\x99\xe3\x82\x8b\xe3\x80\x82\n\xe5\xbd\xbc\xe5\xa5\xb3\xe3\x81\xaf\xe7\xad\x94\xe3\x81\x88\xe3\x81\xaa\xe3\x81\x8b\xe3\x81\xa3\xe3\x81\x9f\xe3\x80\x82\n' > "$work/project/scene.txt"

db="$work/check.db"
project=$("$headless" --db "$(cygpath -w "$db")" project create "NVDA check" ja en "$(cygpath -w "$work/project")" 2>/dev/null \
  | python -c "import sys, json; print(json.load(sys.stdin)['id'])")
"$headless" --db "$(cygpath -w "$db")" file import "$project" "$(cygpath -w "$work/project/scene.txt")" >/dev/null 2>&1

UI_HARNESS_LANE=housecat PSModulePath= powershell -NoProfile -ExecutionPolicy Bypass \
  -File "$(cygpath -w "$harness/Test-Nvda.ps1")" \
  -Exe "$(cygpath -w "$slint")" \
  -Arguments "--db $(cygpath -w "$db") --open-project 0" \
  -Steps "$(cygpath -w "$here/housecat-nvda.psd1")" \
  -WorkDirectory "$(cygpath -w "$work/nvda")" \
  -ReportPath "$(cygpath -w "$work/nvda-report.txt")"
