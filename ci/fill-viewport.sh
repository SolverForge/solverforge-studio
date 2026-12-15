#!/usr/bin/env bash
# Open Fill on the revised month roster (505 open shifts), then let ranking finish.
set -euo pipefail
tree=$(mktemp "${TMPDIR:?}/fill-tree.XXXXXXXX")
trap 'rm -f "$tree"' EXIT
lumen-cli tree "${1:?Supply the Lumen session}" > "$tree"
count=$(rg -o '"id":\s*"entry"' "$tree" | wc -l)
if (( count > 12 )); then
    printf 'Fill built %s shift groups for one viewport.\n' "$count" >&2
    exit 1
fi
jq -e 'any(..|objects; .props.text? == "505 open items") and
    any(..|objects; .id? == "entry" and .rect[3] > 0 and
        any(..|objects; .props.text? == "Mon 1 Mar 07:00–15:00 early") and
        any(..|objects; .props.text? == "Apply to copy" and .enabled != false))' "$tree" >/dev/null
printf '505 open shifts; %s shift groups instantiated.\n' "$count"
