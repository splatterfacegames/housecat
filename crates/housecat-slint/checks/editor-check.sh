#!/usr/bin/env bash
# The segment editor, end to end, with real key presses: a self-test of
# housecat-slint in the manner of a person using it.
#
#   crates/housecat-slint/checks/editor-check.sh <housecat-slint.exe> <housecat-headless.exe> <ui-harness dir> <work dir>
#
# It builds a scratch database with one project and a four-line Japanese
# file, drives the window through jethaForge's tools/ui-harness (which takes
# the machine-wide run lock and never sends a key unless the app owns the
# foreground window), then reads the database back and checks what was stored.
# Needs the harness at jethaForge eb635f9 or later, python on PATH, and an
# unlocked desktop. Exit code 0 means every check passed.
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
project=$("$headless" --db "$(cygpath -w "$db")" project create "Editor check" ja en "$(cygpath -w "$work/project")" 2>/dev/null \
  | python -c "import sys, json; print(json.load(sys.stdin)['id'])")
"$headless" --db "$(cygpath -w "$db")" file import "$project" "$(cygpath -w "$work/project/scene.txt")" >/dev/null 2>&1

set +e
# A long autosave delay, so the "Unsaved" state can be read without racing
# the timer; the script waits for the autosave where it checks it.
HOUSECAT_AUTOSAVE_MS=4000 UI_HARNESS_LANE=housecat PSModulePath= powershell -NoProfile -ExecutionPolicy Bypass \
  -File "$(cygpath -w "$here/editor-check.ps1")" \
  -Exe "$(cygpath -w "$slint")" \
  -Database "$(cygpath -w "$db")" \
  -HarnessDirectory "$(cygpath -w "$harness")" \
  -ReportPath "$(cygpath -w "$work/window-report.txt")"
window=$?
set -e

# What the window did must be what the database holds.
set +e
python - "$db" <<'PY'
import sqlite3
import sys

connection = sqlite3.connect(sys.argv[1])
rows = connection.execute("select idx, status, target, edit_revision from segments order by idx").fetchall()
operations = connection.execute(
    "select kind, actor_id, count(*) from operations group by kind, actor_id").fetchall()
expected = [
    (0, "reviewed", "Good morning."),
    (1, "draft", "The bridge was quiet."),
    (2, "draft", "Halcyon sails before dawn."),
    (3, "draft", ""),
]
failed = 0


def check(condition, name, detail=""):
    global failed
    print(("PASS  " if condition else "FAIL  ") + name + ("" if condition else "\n        " + detail))
    failed += 0 if condition else 1


for (index, status, target), row in zip(expected, rows):
    check(row[1] == status and row[2] == target,
          f"database: segment {index + 1} is {status} with target {target!r}", repr(row))
check(rows[3][3] == 0, "database: the untouched segment is still at revision 0", repr(rows[3]))
check(rows[0][3] == 1, "database: confirm wrote text and status as one revision", repr(rows[0]))
check(operations == [("edit_segment", "desktop:local", 3)],
      "database: exactly three edit operations, all by desktop:local", repr(operations))
print(f"\ndatabase: {len(expected) + 3 - failed} passed, {failed} failed")
sys.exit(failed)
PY
database=$?
set -e
exit $((window + database))
