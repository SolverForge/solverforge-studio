#!/usr/bin/env bash
# Run on a settled map. A refresh must retain the actual pixels and revision.
set -euo pipefail
session=${1:?Supply the Lumen session}
dir=$(mktemp -d "${TMPDIR:?}/route-redraw.XXXXXXXX")
printf 'Frames: %s\n' "$dir"
frame() {
    lumen-cli frame "$session" "$dir/$1.png" >/dev/null
    lumen-cli tree "$session" > "$dir/$1.json"
}
frame before
read -r x y < <(jq -er '[..|objects|select(.props.text?=="Plan" and (.type|startswith("StudioButton")))|.rect] | select(length==1)|.[0]|"\((.[0]+.[2]/2)|floor) \((.[1]+.[3]/2)|floor)"' "$dir/before.json")
crop=$(jq -er '..|objects|select(.id?=="surface" and .rect[2]>0 and .rect[3]>0)|.rect|"\(.[2])x\(.[3])+\(.[0])+\(.[1])"' "$dir/before.json")
revision=$(jq -er '..|objects|.props.text? // empty|select(test("^[0-9a-f]{10}$"))' "$dir/before.json")
lumen-cli click "$session" "$x" "$y" >/dev/null
sleep .15
frame pending
jq -e --arg rev "$revision" 'any(..|objects; .props.text? == ($rev+"  ·  redrawing…"))' "$dir/pending.json" >/dev/null
for ((i=0;i<120;i++)); do
    lumen-cli tree "$session" > "$dir/latest.json"
    if jq -e 'all(..|objects; .props.text? != "Loading…")' "$dir/latest.json" >/dev/null; then break; fi
    sleep .25
done
frame after
jq -e --arg rev "$revision" 'any(..|objects; .props.text? == $rev) and any(..|objects; .id?=="surface" and .enabled!=false)' "$dir/after.json" >/dev/null
for state in before pending after; do
    magick "$dir/$state.png" -crop "$crop" +repage "$dir/$state-map.png"
done
for state in pending after; do
    magick compare -metric AE "$dir/before-map.png" "$dir/$state-map.png" null: 2>&1 || { printf ' Map changed: %s\n' "$state"; exit 1; }
    printf ' differing pixels: %s · %s\n' "$state" "$revision"
done
