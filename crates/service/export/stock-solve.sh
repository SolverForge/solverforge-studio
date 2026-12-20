#!/bin/sh
# The host interprets EOF on its control channel as a cancellation.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/solve.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
# The host reads one line, then treats subsequent lines as controls.
# Validate the whole file and emit exactly one newline-terminated request.
jq -ces --slurpfile card model.json '
    if length == 1 and .[0].command == "solve" and .[0].model == $card[0].model
        and (.[0].plan | type == "object") then .[0]
    else error("Expected one solve request for the exported model") end' \
    < "${1:-solve.json}" > "$work/request" || exit 1
mkfifo "$work/controls"
package=$(jq -er '.package // "solverforge-workbench"' model.json)
cargo run --quiet --locked --release -p "$package" < "$work/controls" &
worker=$!
exec 3> "$work/controls"
cat "$work/request" >&3
wait "$worker"
