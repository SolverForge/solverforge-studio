#!/usr/bin/env bash
# List every workspace dependency and its license, for the packaged notices.
# Replaces the dependency half of the retired baseline check. Run from the
# repository root (or anywhere; paths are resolved from this script).
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-target/licenses.tsv}
mkdir -p "$(dirname "$out")"
: > "$out"
for manifest in Cargo.toml workers/workbench/engine/Cargo.toml; do
    cargo metadata --format-version 1 --locked --manifest-path "$manifest" |
        jq -er --arg manifest "$manifest" '.packages | sort_by(.name,.version)[] |
            [$manifest,.name,.version,(.source // "local"),
            (.license // (if .source == null then "Apache-2.0" else error(.name + " missing license") end))] | @tsv' >> "$out"
done
echo "$out"
