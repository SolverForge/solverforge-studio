#!/usr/bin/env bash
# Run with a clean Field service routing → Shifts → marco-mon editor open in Lumen.
# Moving focus between fields must not stage a change or normalize the timestamp.
set -euo pipefail
session=${1:?Supply the Lumen session with marco-mon open}
read_tree() { lumen-cli tree "$session"; }
clean() {
    jq -e 'any(.. | objects; .props.text? == "marco-mon") and
        (any(.. | objects; (.props.text? // "") | endswith("not saved")) | not)' >/dev/null
}
focus() {
    local coords
    coords=$(jq -er --arg text "$1" '[.. | objects | select(.props.text == $text and (.type | test("^TextField(_QMLTYPE_[0-9]+)?$"))) | .rect]
        | select(length == 1) | .[0] | "\((.[0]+.[2]/2)|floor) \((.[1]+.[3]/2)|floor)"' <<<"$tree")
    local x y
    read -r x y <<<"$coords"
    lumen-cli click "$session" "$x" "$y" >/dev/null
}
tree=$(read_tree)
clean <<<"$tree" || { printf 'Open marco-mon without pending changes.\n' >&2; exit 1; }
focus 2027-02-01T07:30
focus 2027-02-01T17:30
tree=$(read_tree)
clean <<<"$tree" || { printf 'Focus alone staged a shift change.\n' >&2; exit 1; }
printf 'Changing focus left the shift untouched.\n'
