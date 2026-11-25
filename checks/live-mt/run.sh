#!/usr/bin/env bash
# run.sh <housecat-slint> <empty self-test folder> [model] [corpus folder]
#
# The self-test with a live model (issues #10, #12), and the real-world
# corpus (issue #8) when a corpus folder is given. The OpenRouter key comes
# from `bws` into the proxy's environment only: the app never holds it, and
# nothing prints it.
set -u
app=$1
dir=$2
model=${3:-openai/gpt-4o-mini}
corpus=${4:-}
here=$(cd "$(dirname "$0")" && pwd)
export PYTHONIOENCODING=utf-8
log="$(dirname "$dir")/$(basename "$dir")-proxy.jsonl"
rm -f "$log"
port=$((20000 + RANDOM % 20000))
token=$(python -c "import secrets; print(secrets.token_hex(16))")
OPENROUTER_API_KEY=$(bws secret list | python -c "import json,sys; print(next(s['value'] for s in json.load(sys.stdin) if s['key']=='OPENROUTER_API_KEY'))") \
  python "$here/proxy.py" "$port" "$log" "$model" "$token" &
proxy=$!
trap 'kill $proxy 2>/dev/null' EXIT
for _ in $(seq 50); do (echo > /dev/tcp/127.0.0.1/$port) 2>/dev/null && break; sleep 0.1; done
env HOUSECAT_LIVE_MT_ENDPOINT="http://127.0.0.1:$port/$token" HOUSECAT_MT_MODEL="$model" \
  ${corpus:+HOUSECAT_FORMAT_CORPUS="$(cygpath -w "$corpus" 2>/dev/null || echo "$corpus")"} \
  "$app" --selftest "$dir" > "$dir.out" 2>&1
status=$?
grep -E "journeys passed" "$dir/report.txt"
grep -E "FAIL" "$dir/report.txt" | cut -c1-300 | head -10
echo "self-test exit $status"
python "$here/judge.py" "$dir" "$log"; live=$?
if [ -n "$corpus" ]; then python "$here/../format-corpus/judge.py" "$dir"; formats=$?; else formats=0; fi
[ $status -eq 0 ] && [ $live -eq 0 ] && [ $formats -eq 0 ]
