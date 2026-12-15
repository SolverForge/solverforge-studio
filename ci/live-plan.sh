#!/usr/bin/env bash
# Start on a month roster with a 16+ second solve configured. Use isolated data.
set -euo pipefail
session=${1:?Supply the Lumen session}
dir=$(mktemp -d "${TMPDIR:?}/live-plan.XXXXXXXX")
printf 'Evidence: %s\n' "$dir"
click() {
    local x y
    read -r x y < <(jq -er --arg label "$1" '[..|objects|select(.props.text?==$label and (.type|startswith("StudioButton")) and .enabled!=false)|.rect]|select(length==1)|.[0]|"\((.[0]+.[2]/2)|floor) \((.[1]+.[3]/2)|floor)"' "$dir/tree.json") || return 1
    lumen-cli click "$session" "$x" "$y" >/dev/null
}
probe() { lumen-cli tree "$session" > "$dir/tree.json"; }
probe
click Solve
for ((i=0;i<32;i++)); do
    sleep .25
    probe
    if click 'Inspect plan'; then break; fi
done
seen=''
for ((i=0;i<50;i++)); do
    sleep .4
    probe
    rev=$(jq -r '..|objects|.props.text? // empty|select(test("^[0-9a-f]{10}$"))' "$dir/tree.json")
    if ! jq -e 'any(..|objects; (.props.text? // "")|contains("1 solving"))' "$dir/tree.json" >/dev/null; then break; fi
    if [[ -n $rev && $rev != "$seen" ]]; then
        cp "$dir/tree.json" "$dir/$rev.json"
        lumen-cli frame "$session" "$dir/$rev.png" >/dev/null
        printf 'Drawing during search: %s\n' "$rev"
        if [[ -n $seen ]]; then exit 0; fi
        seen=$rev
    fi
done
printf 'Expected two distinct drawings during search.\n' >&2
exit 1
