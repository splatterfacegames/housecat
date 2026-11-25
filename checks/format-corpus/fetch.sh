#!/usr/bin/env bash
# fetch.sh <corpus folder>: download the real-world corpus for issue #8 and
# check every file against its recorded SHA-256. The files belong to their
# projects and are not committed; each line names its source.
set -u
out=$1
mkdir -p "$out"
failed=0
while read -r sha name url; do
  [ -z "$sha" ] || [ "${sha:0:1}" = "#" ] && continue
  curl -sL -m 60 -o "$out/$name" "$url" || { echo "FAIL $name: download"; failed=1; continue; }
  have=$(sha256sum "$out/$name" | cut -d' ' -f1)
  if [ "$have" = "$sha" ]; then echo "ok   $name"; else echo "FAIL $name: sha256 $have, recorded $sha"; failed=1; fi
done < "$(dirname "$0")/corpus.txt"
exit $failed
