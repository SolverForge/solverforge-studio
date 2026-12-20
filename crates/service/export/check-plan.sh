#!/bin/sh
set -eu
package=$(jq -er '.package // "solverforge-workbench"' model.json) || exit 1
request=$(jq -ces --slurpfile card model.json '
    if length == 1 and .[0].model == $card[0].model and .[0].command == "evaluate"
        and (.[0].plan | type == "object") then .[0]
    else error("Expected one evaluate request for the exported model") end' "${1:-evaluate.json}") || exit 1
result=$(printf '%s\n' "$request" | cargo run --quiet --locked --release -p "$package") || exit 1
printf '%s\n' "$result" | jq -es '
    if length == 1 and .[0].event == "evaluated" and (.[0].feasible | type == "boolean") then .[0] | {score,feasible,analysis}
    else error("No evaluation result") end' || exit 1
printf '%s\n' "$result" | jq -e '.feasible == true' >/dev/null || exit 2
