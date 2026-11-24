#!/usr/bin/env bash
# Keep the CI build cache from filling the runner host's disk.
#
# The cargo jobs keep their target directories under $HOME/.cache/housecat-ci
# between runs. The host is shared with other runners and its disks are
# nearly full; this cache once reached 28 GB and stopped every runner on the
# machine. When the cache is over the limit the whole of it is deleted and
# the run rebuilds from scratch: slower once, and bounded.
#
#   HOUSECAT_CI_CACHE_DIR       the cache (default $HOME/.cache/housecat-ci)
#   HOUSECAT_CI_CACHE_LIMIT_GB  the limit in GB (default 15)
set -euo pipefail

cache="${HOUSECAT_CI_CACHE_DIR:-$HOME/.cache/housecat-ci}"
limit_gb="${HOUSECAT_CI_CACHE_LIMIT_GB:-15}"

case "$cache" in
  */housecat-ci) ;;
  *) echo "::error::refusing to manage $cache: the cache directory must be named housecat-ci"; exit 1 ;;
esac

if [[ ! -d "$cache" ]]; then
  echo "No build cache at $cache yet."
  exit 0
fi

used_kb=$(du -sk "$cache" | cut -f1)
limit_kb=$((limit_gb * 1024 * 1024))
echo "Build cache at $cache: $((used_kb / 1024)) MB used, limit ${limit_gb} GB."
df -h "$cache" | tail -1 || true

if (( used_kb > limit_kb )); then
  echo "::warning::the build cache was over ${limit_gb} GB and has been deleted; this run rebuilds from scratch"
  rm -rf "$cache"
fi
