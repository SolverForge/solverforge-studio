#!/usr/bin/env bash
# Open a completed Turin run in Lumen and focus Marco's Monday route.
set -euo pipefail
session=${1:?Supply the Lumen session}
route='Marco Ferrero · Mon 1 Feb'
focused() {
    lumen-cli tree "$session" | jq -e --arg route "$route" 'any(.. | objects;
        .props.text? == $route and (.type | startswith("TextField")))' >/dev/null
}
click() {
    local coords x y
    coords=$(lumen-cli tree "$session" | jq -er --arg label "$1" '
        [.. | objects | select(.props.text? == $label and (.type | startswith("StudioButton"))) | .rect]
        | select(length == 1) | .[0] | "\((.[0]+.[2]/2)|floor) \((.[1]+.[3]/2)|floor)"')
    read -r x y <<<"$coords"
    lumen-cli click "$session" "$x" "$y" >/dev/null
    sleep .25
}
focused || { printf 'Select %s first.\n' "$route" >&2; exit 2; }
click Timeline
click Map
focused || { printf 'Timeline discarded route focus.\n' >&2; exit 1; }
click Plan
for ((i=0; i<30; ++i)); do
    tree=$(lumen-cli tree "$session")
    if jq -e 'all(.. | objects; .props.text? != "Loading…")' <<<"$tree" >/dev/null; then
        focused || { printf 'Refresh discarded route focus.\n' >&2; exit 1; }
        printf 'Route retained after timeline and refresh.\n'
        exit 0
    fi
    sleep .2
done
exit 1
