#!/bin/sh
set -eu
sha256sum --strict --quiet -c SHA256SUMS
jq -e '.schema == 1' model.json >/dev/null
package=$(jq -er '.package // "solverforge-workbench"' model.json)
cargo build --locked --release -p "$package"
engine() { cargo run --quiet --locked --release -p "$package"; }
model=$(jq -er '.model' model.json)
description=$(jq -cn --arg model "$model" '{command:"describe",model:$model}' | engine)
printf '%s\n' "$description" | jq -e --slurpfile map mapping.json '
    .event == "described" and $map[0].schema == 1 and
    ({model,tables,constraints} == ($map[0] | {model,tables,constraints}))' >/dev/null
if ! jq -e '.include_data' model.json >/dev/null; then
    printf 'Built and described %s. No run data included.\n' "$model"
    exit 0
fi
work=$(mktemp -d "${TMPDIR:-/tmp}/stock.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
engine < evaluate.json > "$work/evaluation"
jq -e --slurpfile card model.json 'select(.event=="evaluated" and .score==$card[0].run.score and .feasible==$card[0].run.feasible) | {score,feasible}' "$work/evaluation"
if engine < invalid.json > "$work/rejection"; then
    printf '%s\n' 'Engine accepted malformed input.' >&2
    exit 1
fi
jq -e 'select(.event=="error" and .error.code=="invalid_plan") | .error' "$work/rejection"
# An evaluation must never enter the solve control loop, even as a second line.
jq -c . solve.json evaluate.json > "$work/multiple"
for input in evaluate.json "$work/multiple"; do
    status=0
    timeout 5 sh solve.sh "$input" > "$work/output" 2> "$work/error" || status=$?
    if [ "$status" != 1 ] || [ -s "$work/output" ]; then
        printf '%s\n' 'Expected solve.sh to reject the request before starting the engine.' >&2
        exit 1
    fi
done
sh solve.sh > "$work/events"
jq -e 'select(.event=="done" and .status=="completed" and (.plan|type)=="object") | {score,feasible}' "$work/events"
sha256sum --strict --quiet -c SHA256SUMS
printf '%s\n' 'Saved evaluation matched, malformed input rejected, fresh solve completed.'
