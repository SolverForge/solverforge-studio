#!/usr/bin/env bash
# Open a destination in hosted Studio. Check the title, rule and rail on the same frame.
set -euo pipefail
lumen-cli tree "${1:?Supply the Lumen session}" | jq -er --arg title "${2:-Runs}" '
    first(..|objects|select(.id?=="rail")) as $rail |
    first($rail|..|objects|select(.type?=="Image" and (.rect[3]==28 or .id=="lockup"))|.rect) as $logo |
    first(..|objects|select(.type?=="Crumb" and .props.text?==$title)|.rect) as $heading |
    first($rail|..|objects|select(.type?=="Rectangle" and .rect[3]==1)|.rect[1]) as $left |
    first(..|objects|select(.type?=="Rule" and .rect[0]>=$rail.rect[0]+$rail.rect[2])|.rect) as $rule |
    $rule[1] as $right |
    if $rule[0]!=$rail.rect[0]+$rail.rect[2]+1 or $rule[3]!=1 or ($rule[0]+$rule[2])!=.windows[0].origin[0]+.windows[0].size[0] then error("Header rule does not span the workspace") else . end |
    (($logo[1]+$logo[3]/2)-($heading[1]+$heading[3]/2)) as $offset |
    "Centre offset: \($offset) px; separators: \($left), \($right)",
    if $left!=$right or $offset < -0.5 or $offset > 0.5 then error("Misaligned workspace header") else "Header aligned" end'
