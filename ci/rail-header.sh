#!/usr/bin/env bash
# Open Runs in a hosted Studio window. Check both the title and its separator.
set -euo pipefail
lumen-cli tree "${1:?Supply the Lumen session}" | jq -er '
    first(..|objects|select(.id?=="rail")) as $rail |
    first($rail|..|objects|select(.type?=="Image" and (.rect[3]==28 or .id=="lockup"))|.rect) as $logo |
    first(..|objects|select(.type?=="Crumb" and .props.text?=="Runs")|.rect) as $title |
    first($rail|..|objects|select(.type?=="Rectangle" and .rect[3]==1)|.rect[1]) as $left |
    first(..|objects|select(.type?=="Rule" and .rect[0]>=$rail.rect[0]+$rail.rect[2])|.rect[1]) as $right |
    (($logo[1]+$logo[3]/2)-($title[1]+$title[3]/2)) as $offset |
    "Centre offset: \($offset) px; separators: \($left), \($right)",
    if $left!=$right or $offset < -0.5 or $offset > 0.5 then error("Misaligned workspace header") else "Header aligned" end'
