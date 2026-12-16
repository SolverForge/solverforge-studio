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
snapshot() {
    jq -ce '[..|objects|select(.type?=="SearchTrace")|[..|objects|.props.text? // empty]] as $plots |
        ($plots[] | select(.[0]=="Saved plan")) as $saved |
        ($plots[] | select(.[0]=="Search history")) as $live |
        [..|objects|.props.text? // empty|select(test("^[0-9a-f]{10}$"))] as $rev |
        select(($rev|length)==1 and ($saved|length)>=10) |
        {drawing:[$rev[0],$saved[1],$saved[4:]],live:$live[1]}' "$dir/tree.json"
}
check_hold() {
    click 'Hold view'
    sleep .4
    probe
    local held current
    held=$(snapshot)
    for ((j=0;j<20;j++)); do
        sleep .4
        probe
        current=$(snapshot)
        jq -e --argjson held "$held" '.drawing==$held.drawing' <<<"$current" >/dev/null
        if jq -e --argjson held "$held" '.live!=$held.live' <<<"$current" >/dev/null; then
            printf 'Held: %s while history advanced to %s\n' "$held" "$current"
            lumen-cli frame "$session" "$dir/held.png" >/dev/null
            click 'Follow latest'
            for ((k=0;k<30;k++)); do
                sleep .4
                probe
                current=$(snapshot) || continue
                if jq -e --argjson held "$held" '.drawing[0]!=$held.drawing[0] and .drawing[1]!=$held.drawing[1]' <<<"$current" >/dev/null; then
                    printf 'Resumed: %s\n' "$current"
                    return 0
                fi
            done
            break
        fi
    done
    printf 'Expected a held drawing and score followed by a newer saved plan.\n' >&2
    return 1
}
probe
click Solve
for ((i=0;i<32;i++)); do
    sleep .25
    probe
    if jq -e 'any(..|objects; (.props.text? // "")|contains("1 solving"))' "$dir/tree.json" >/dev/null && click 'Inspect plan'; then break; fi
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
        if [[ -n $seen ]]; then check_hold; exit 0; fi
        seen=$rev
    fi
done
printf 'Expected two distinct drawings during search.\n' >&2
exit 1
