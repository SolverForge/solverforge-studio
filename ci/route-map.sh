#!/usr/bin/env bash
# Open a completed Turin run with All routes selected in Lumen.
set -euo pipefail
session=${1:?Supply the Lumen session}
tree=$(lumen-cli tree "$session")
jq -e 'any(..|objects; .props.text? == "All routes")' <<<"$tree" >/dev/null
jq -e 'any(..|objects; .id? == "streetLayer" and .rect[2]>0 and .rect[3]>0) and
    any(..|objects; .props.text? == "Fit all") and
    any(..|objects; (.props.text? // "") | endswith(" stops outside view"))' <<<"$tree" >/dev/null || {
    printf 'Missing street layer, full extent control or offscreen stop count.\n' >&2
    exit 1
}
