#!/usr/bin/env bash
# List every workspace dependency and its license, for the packaged notices.
# Replaces the dependency half of the retired baseline check. Run from the
# repository root (or anywhere; paths are resolved from this script).
set -euo pipefail
cd "$(dirname "$0")/.."
out=${1:-target/licenses.tsv}
mkdir -p "$(dirname "$out")"
: > "$out"
for manifest in Cargo.toml engine/Cargo.toml; do
    cargo metadata --format-version 1 --locked --manifest-path "$manifest" |
        jq -er --arg manifest "$manifest" '
            (.workspace_root + "/") as $root |
            (.metadata["generated-licenses"] // {}) as $generated |
            .packages | sort_by(.name,.version)[] |
            (.license // $generated[.manifest_path | ltrimstr($root)]) as $license |
            if ($license | length) == 0 then error(.name + " missing license") end |
            [$manifest,.name,.version,(.source // "local"),$license] | @tsv' >> "$out"
done
echo "$out"
