#!/usr/bin/env bash
# install-check.sh <HouseCat.msi> <work dir> [<newer.msi> <newest.msi>]
#
# Installs HouseCat's MSI into a scratch folder, checks the installed app,
# and uninstalls it. Windows only (msiexec, cmdkey, reg).
#
# The installed app is only ever started with HOUSECAT_SELFTEST=1, a scratch
# data folder and a test credential service, so it refuses to run on the
# real data or the real keys. This script also refuses before installing if
# the scratch folder resolves inside a real HouseCat data root.
#
# Checks, in order:
#   install    into <work>/prefix; the files, the Start menu shortcut and the
#              Apps & features entry are there
#   location   the installed app resolves the scratch folder, and with no
#              override it refuses (it would have been the real data)
#   default    the default it refuses (named in the refusal) is the Tauri
#              app's folder
#   keys       a credential written under the test service, named as keyring
#              names it (<key>.<service>), is the one the installed app finds
#   backups    a second start backs the database up into <data>/backups
#   selftest   every journey on the installed binary
#   headless   the installed command line opens the scratch database
#   upgrade    (with two newer MSIs) one with no folder given stays in the
#              remembered folder; one given INSTALLFOLDER moves there and
#              the old folder goes
#   uninstall  the files, shortcut and entry are gone; the data is not
set -u
export MSYS_NO_PATHCONV=1
msi=$(cygpath -w "$1")
work=$2
newer=${3:+$(cygpath -w "$3")}
newest=${4:+$(cygpath -w "$4")}
mkdir -p "$work"
work=$(cd "$work" && pwd)
prefix="$work/prefix"
data="$work/data"
service="com.housecat.installcheck.$$"
log="$work/install-check.log"
: > "$log"
failed=0
ok()   { echo "ok   $*" | tee -a "$log"; }
bad()  { echo "FAIL $*" | tee -a "$log"; failed=1; }
stop() { echo "STOP $*" | tee -a "$log"; exit 2; }
lower() { cygpath -w "$1" | tr '[:upper:]' '[:lower:]'; }

# Refuse to go near the real data.
for root in "$APPDATA/housecat" "$APPDATA/com.housecat.app" "$LOCALAPPDATA/com.housecat.app"; do
  r=$(lower "$root"); d=$(lower "$data")
  case "$d" in "$r"|"$r"\\*) stop "the scratch data folder $data is inside the real data root $root";; esac
done
# A per-user MSI is registered under HKCU\Software\Microsoft\Installer\Products.
registered() {
  powershell -NoProfile -Command "@(Get-ChildItem 'HKCU:\Software\Microsoft\Installer\Products' -ErrorAction SilentlyContinue | Get-ItemProperty | Where-Object { \$_.ProductName -eq 'HouseCat' }).Count" | tr -d '\r'
}
if [ "$(registered)" != "0" ]; then
  stop "HouseCat's MSI is already installed for this user; this check would replace that install"
fi

app="$prefix/HouseCat/housecat-slint.exe"
cli="$prefix/HouseCat/housecat-headless.exe"
shortcut="$APPDATA/Microsoft/Windows/Start Menu/Programs/HouseCat.lnk"
scratch_env=(env HOUSECAT_SELFTEST=1 HOUSECAT_DB="$(cygpath -w "$data/housecat.db")" HOUSECAT_DATA_DIR="$(cygpath -w "$data")" HOUSECAT_CREDENTIAL_SERVICE="$service")

# install
msiexec /i "$msi" "INSTALLFOLDER=$(cygpath -w "$prefix/HouseCat")\\" /qn /l*v "$(cygpath -w "$work/install.msi.log")"
rc=$?
[ $rc -eq 0 ] && ok "install: msiexec exit 0" || stop "install: msiexec exit $rc (see $work/install.msi.log)"
for file in "$app" "$cli" "$prefix/HouseCat/README.md"; do
  [ -f "$file" ] && ok "install: $(basename "$file")" || bad "install: $file is missing"
done
[ -f "$shortcut" ] && ok "install: Start menu shortcut" || bad "install: no shortcut at $shortcut"
[ "$(registered)" = "1" ] && ok "install: Windows Installer has HouseCat registered (Apps & features)" || bad "install: HouseCat is not registered"

# location
where=$("${scratch_env[@]}" "$app" --where 2>>"$log")
echo "$where" >> "$log"
py() { python -c "import json,sys; w=json.loads(sys.argv[1]); print($1)" "$where"; }
[ "$(py 'w["isolated"]')" = "True" ] && ok "location: the scratch run is isolated" || bad "location: not isolated: $where"
[ "$(lower "$(py 'w["data_dir"]')")" = "$(lower "$data")" ] && ok "location: data in $(py 'w["data_dir"]')" || bad "location: data_dir is $(py 'w["data_dir"]')"
[ "$(py 'w["credential_service"]')" = "$service" ] && ok "location: credentials under $service" || bad "location: service $(py 'w["credential_service"]')"
refusal=$(env -u HOUSECAT_DB -u HOUSECAT_DATA_DIR HOUSECAT_SELFTEST=1 HOUSECAT_CREDENTIAL_SERVICE="$service" "$app" --where 2>&1)
rc=$?
echo "$refusal" >> "$log"
[ $rc -eq 2 ] && echo "$refusal" | grep -q "refusing" && ok "location: with no override it refuses: $(echo "$refusal" | head -1 | cut -c1-120)" \
  || bad "location: with no override it did not refuse (exit $rc): $refusal"

# default: the folder it refused is the Tauri app's (the refusal names it;
# the installed app is never started on it)
expected=$(cygpath -w "$APPDATA/housecat/HouseCat/data" | tr '[:upper:]' '[:lower:]')
if echo "$refusal" | tr '[:upper:]' '[:lower:]' | grep -qF "resolved to $expected)"; then
  ok "default: the platform default is $expected, the folder the Tauri app used"
else
  bad "default: the refusal did not name $expected: $refusal"
fi

# keys
target="deepl_api_key.$service"
cmdkey /generic:"$target" /user:deepl_api_key /pass:install-check >/dev/null
stored=$("${scratch_env[@]}" "$app" --where 2>/dev/null | python -c "import json,sys; print(json.load(sys.stdin)['keys_stored']['deepl'])")
[ "$stored" = "True" ] && ok "keys: the installed app finds the credential $target" || bad "keys: $target was not found (deepl stored: $stored)"
cmdkey /delete:"$target" >/dev/null
gone=$("${scratch_env[@]}" "$app" --where 2>/dev/null | python -c "import json,sys; print(json.load(sys.stdin)['keys_stored']['deepl'])")
[ "$gone" = "False" ] && ok "keys: deleting it clears it" || bad "keys: still stored after delete"

# backups
for run in 1 2; do
  "${scratch_env[@]}" "$app" --hold 2 >>"$log" 2>&1 || bad "backups: start $run exited $?"
done
[ -f "$data/housecat.db" ] && ok "backups: the database is in the scratch folder" || bad "backups: no database at $data/housecat.db"
count=$(ls "$data/backups" 2>/dev/null | wc -l)
[ "$count" -ge 1 ] && ok "backups: $count backup(s) in $data/backups" || bad "backups: no backup after a second start"

# selftest
"$app" --selftest "$(cygpath -w "$work/selftest")" >"$work/selftest.out" 2>&1
rc=$?
summary=$(grep -E "journeys passed" "$work/selftest/report.txt" 2>/dev/null | head -1)
[ $rc -eq 0 ] && ok "selftest: $summary" || bad "selftest: exit $rc, $summary"

# headless
listed=$("${scratch_env[@]}" "$cli" --db "$(cygpath -w "$data/housecat.db")" project list 2>>"$log")
echo "$listed" | python -c "import json,sys; json.load(sys.stdin)" 2>/dev/null \
  && ok "headless: project list on the scratch database" || bad "headless: $listed"

# upgrade
if [ -n "$newer" ] && [ -n "$newest" ]; then
  msiexec /i "$newer" /qn /l*v "$(cygpath -w "$work/upgrade1.msi.log")"
  rc=$?
  [ $rc -eq 0 ] && [ -f "$app" ] && [ "$(registered)" = "1" ]     && ok "upgrade: with no folder given it stays in $prefix/HouseCat, registered once" || bad "upgrade: exit $rc, app there: $([ -f "$app" ] && echo yes || echo no), registered $(registered)"
  moved="$prefix/moved/HouseCat"
  msiexec /i "$newest" "INSTALLFOLDER=$(cygpath -w "$moved")\\" /qn /l*v "$(cygpath -w "$work/upgrade2.msi.log")"
  rc=$?
  [ $rc -eq 0 ] && [ -f "$moved/housecat-slint.exe" ] && [ ! -e "$app" ] && [ "$(registered)" = "1" ]     && ok "upgrade: given INSTALLFOLDER it moves there and the old folder's files go" || bad "upgrade: exit $rc, new there: $([ -f "$moved/housecat-slint.exe" ] && echo yes || echo no), old there: $([ -e "$app" ] && echo yes || echo no)"
  app="$moved/housecat-slint.exe"; cli="$moved/housecat-headless.exe"; installed="$moved"; msi="$newest"
else
  installed="$prefix/HouseCat"
fi

# uninstall
msiexec /x "$msi" /qn /l*v "$(cygpath -w "$work/uninstall.msi.log")"
rc=$?
[ $rc -eq 0 ] && ok "uninstall: msiexec exit 0" || bad "uninstall: msiexec exit $rc"
[ ! -e "$app" ] && [ ! -e "$cli" ] && ok "uninstall: the binaries are gone" || bad "uninstall: binaries remain"
[ ! -e "$installed" ] && ok "uninstall: the install folder is gone" || bad "uninstall: $installed remains"
[ ! -e "$shortcut" ] && ok "uninstall: the shortcut is gone" || bad "uninstall: the shortcut remains"
[ "$(registered)" = "0" ] && ok "uninstall: HouseCat is no longer registered" || bad "uninstall: HouseCat is still registered"
[ -f "$data/housecat.db" ] && [ "$(ls "$data/backups" | wc -l)" -ge 1 ] \
  && ok "uninstall: the data and its backups are kept" || bad "uninstall: the data was removed"

[ $failed -eq 0 ] && echo "install check passed" | tee -a "$log" || echo "install check FAILED" | tee -a "$log"
exit $failed
