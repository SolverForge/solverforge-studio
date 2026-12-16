#!/bin/sh
# The host interprets EOF on its control channel as a cancellation.
set -eu
work=$(mktemp -d "${TMPDIR:-/tmp}/solve.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
mkfifo "$work/controls"
package=$(jq -er '.package // "solverforge-workbench"' model.json)
cargo run --quiet --locked --release -p "$package" < "$work/controls" &
worker=$!
exec 3> "$work/controls"
cat "${1:-solve.json}" >&3
printf '\n' >&3
wait "$worker"
