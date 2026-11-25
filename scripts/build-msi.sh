#!/usr/bin/env bash
# build-msi.sh <housecat-slint.exe> <housecat-headless.exe> <output.msi>
#
# Builds HouseCat's per-user Windows installer from two release binaries with
# WiX v5 (`dotnet tool install --global wix --version 5.0.2`). The MSI's
# version is the desktop app's Cargo version without any pre-release suffix,
# because Windows Installer versions are numbers only.
set -euo pipefail
slint_exe=$1
headless_exe=$2
output=$3
root=$(cd "$(dirname "$0")/.." && pwd)
version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$root/crates/housecat-slint/Cargo.toml" | head -1)
version=${version%%-*}
# MSI_VERSION overrides it, for an upgrade check (checks/install-check.sh).
version=${MSI_VERSION:-$version}
win() { if command -v cygpath >/dev/null 2>&1; then cygpath -w "$1"; else printf '%s' "$1"; fi; }
mkdir -p "$(dirname "$output")"
wix build "$(win "$root/installer/housecat.wxs")" \
  -arch x64 \
  -d "Version=$version" \
  -d "SlintExe=$(win "$slint_exe")" \
  -d "HeadlessExe=$(win "$headless_exe")" \
  -d "ReadmeFile=$(win "$root/README.md")" \
  -d "IconFile=$(win "$root/installer/housecat.ico")" \
  -o "$(win "$output")"
echo "built $output (version $version)"
