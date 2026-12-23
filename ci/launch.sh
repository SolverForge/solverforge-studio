#!/usr/bin/env bash
set -euo pipefail
# Project guards reject hidden ancestors, including a developer's TMPDIR.
mkdir -p target
pid= service= project=
d=$(mktemp -d)
cleanup() {
    trap '' HUP INT TERM
    if [[ -n ${pid:-} ]]; then
        kill "$pid" 2>/dev/null || true
        wait "$pid" || true
    fi
    if [[ -n ${service:-} ]]; then
        kill "$service" 2>/dev/null || true
        wait "$service" || true
    fi
    rm -rf -- "$d" ${project:+"$project"}
}
trap cleanup EXIT
trap 'exit 1' HUP INT TERM
project=$(mktemp -d "$PWD/target/launch.XXXXXXXX")
mkdir "$project/fixture"
# Exercise the installed payload, not a fallback from the build tree.
bin=$(dirname "$1")
sample="$bin/samples/van-loading"
if [[ $bin == */Contents/MacOS ]]; then sample="$bin/../Resources/samples/van-loading"; fi
while IFS= read -r file; do
    cmp "samples/van-loading/$file" "$sample/$file"
done < packaging/sample-files.txt
"$bin/studio-check" "$sample/load.lp" "$sample/load.lp.mapping.json" > "$d/check.json"
jq -e '.original.status == "optimal" and .parent.objective == 6 and
    .parent.original_feasibility == "pass" and .parent.domain_feasibility == "pass"' "$d/check.json" >/dev/null
cp "$sample/load.lp" "$project/fixture/"
# Headless by default; a bundle that ships only its native platform names it.
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen} QT_QUICK_BACKEND=software
# Own both children so even a failed launch can wait for the exact service.
mkdir -p "$d/state/ipc"
socket="$d/state/ipc/service.sock"
"$bin/studio-service" --data-dir "$d/state" --socket "$socket" &
service=$!
for _ in {1..100}; do
    kill -0 "$service"
    [[ -S $socket ]] && break
    sleep .05
done
test -S "$socket"
"$1" --data-dir "$d/state" --project "$project/fixture" &
pid=$!
for ((i=0;i<60;i++)); do
    kill -0 "$pid"
    # SQLite creates the file before the service commits its schema.
    if [[ -f $d/state/service.db ]] &&
        sqlite3 -readonly -cmd '.timeout 2000' "$d/state/service.db" "select 1 from sqlite_master where type='table' and name='events'" | grep -qx 1 &&
        sqlite3 -readonly -cmd '.timeout 2000' "$d/state/service.db" "select count(*) from events where kind='completed'" | grep -qx 1; then
        sqlite3 -readonly -cmd '.timeout 2000' "$d/state/service.db" 'select name, digest from projects join revisions on projects.id=project_id' | grep -Fx 'fixture|cb4e415d4b5377a6bcaeb2c050ddd370afa5daff85dfeb67807c5c52bacca2a1'
        if [[ -n ${2:-} ]]; then
            # Inspect the loaded module even when Qt debug logging is disabled.
            grep -Fq -- "$(realpath "$2")" "/proc/$pid/maps"
        fi
        exit 0
    fi
    sleep 0.5
done
echo 'Studio did not snapshot the fixture' >&2
exit 1
