#!/usr/bin/env bash
# studio-solver/1 adapter for GLPK's named integer LP files.
set -euo pipefail
d=$(mktemp -d "${TMPDIR:-/tmp}/studio-glpk.XXXXXXXX")
trap 'rm -rf "$d"' EXIT
IFS= read -r request
start=$(date +%s%3N)
base=$(jq -ce 'select(.version=="studio-solver/1")|{version,request}' <<<"$request")
emit() {
    jq -cn --argjson base "$base" --argjson elapsed "$(($(date +%s%3N)-start))" --argjson data "$1" '$base+{elapsed_ms:$elapsed,data:$data}'
}
fail() {
    emit '{"event":"failure","code":"glpk_error","message":"Expected a named LP with integer variables and a positive integer seconds limit. Check GLPK stderr."}'
    exit 0
}
seconds=$(jq -er 'select(.format=="lp" and (.settings|keys)==["seconds"])|.settings.seconds|select(type=="number" and .==floor and .>0 and .<=86400)' <<<"$request") || fail
jq -jr .source <<<"$request" >"$d/input.lp"
emit '{"event":"progress","message":"Starting GLPK"}'
glpsol --lp "$d/input.lp" --tmlim "$seconds" --write "$d/result" --wglp "$d/index" >&2 || fail
status=$(awk '$1=="s" && $2=="mip" {print $5}' "$d/result")
case $status in
    n|u) emit '{"event":"complete","selected":null}'; exit 0 ;;
    f|o) ;;
    *) fail ;;
esac
candidate=$(jq -cen --rawfile idx "$d/index" --rawfile sol "$d/result" --argjson cols "$(jq -c .columns <<<"$request")" '
    ($idx|split("\n")|map(select(startswith("n j "))|split(" ")|{key:.[2],value:.[3]})|from_entries) as $names |
    ($sol|split("\n")) as $lines |
    ($lines|map(select(startswith("j "))|split(" ")|{key:$names[.[1]],value:(.[2]|tonumber)})|from_entries) as $values |
    select(($values|keys)==($cols|sort)) |
    {event:"candidate", values:($cols|map($values[.])), objective:($lines[]|select(startswith("s mip "))|split(" ")[5]|tonumber)}') || fail
emit "$candidate"
emit '{"event":"complete","selected":0}'
