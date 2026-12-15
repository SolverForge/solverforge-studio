#!/usr/bin/env bash
# Open the solved crew-tasks fixture in Inspect plan with a clear filter.
set -euo pipefail
session=${1:?Supply the Lumen session}
log=${XDG_DATA_HOME:-$HOME/.local/share}/lumen/lumen-daemon/run/$session/session.log
tree=$(lumen-cli tree "$session")
jq -e '[..|objects|select(.id?=="task")|.props.text]|sort==["Plumbing","Wiring"]' <<<"$tree" >/dev/null
if rg 'PlanDrawing.qml:.*(TypeError|ReferenceError)' "$log"; then exit 1; fi
read -r x y < <(jq -er '..|objects|select(.id?=="boardFilter")|.rect|"\((.[0]+.[2]/2)|floor) \((.[1]+.[3]/2)|floor)"' <<<"$tree")
lumen-cli click "$session" "$x" "$y" >/dev/null
lumen-cli type "$session" wrng >/dev/null
sleep .4
lumen-cli tree "$session" | jq -e '([..|objects|select(.id?=="task")|.props.text]==["Wiring"]) and any(..|objects;.props.text?=="1 of 2")' >/dev/null
printf 'Crew board: both assignments loaded; wrng selected only Wiring.\n'
