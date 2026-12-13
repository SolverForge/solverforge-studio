#!/usr/bin/env bash
set -euo pipefail
d=$(mktemp -d)
mkdir "$d/fixture"
cp docs/studio/case/load.lp "$d/fixture/"
# Headless by default; a bundle that ships only its native platform names it.
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen} QT_QUICK_BACKEND=software
"$1" --data-dir "$d/state" --project "$d/fixture" &
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
for ((i=0;i<60;i++)); do
    kill -0 "$pid"
    if [[ -f $d/state/service.db ]] && sqlite3 -readonly "$d/state/service.db" "select count(*) from events where kind='completed'" | grep -qx 1; then
        sqlite3 -readonly "$d/state/service.db" 'select name, digest from projects join revisions on projects.id=project_id' | grep -Fx 'fixture|cb4e415d4b5377a6bcaeb2c050ddd370afa5daff85dfeb67807c5c52bacca2a1'
        exit 0
    fi
    sleep 0.5
done
echo 'Studio did not snapshot the fixture' >&2
exit 1
