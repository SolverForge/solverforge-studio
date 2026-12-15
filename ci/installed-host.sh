#!/usr/bin/env bash
# A source checkout on the build machine can conceal an incomplete installation.
set -euo pipefail
host=${1:?Supply the installed Workbench source directory}
if [[ ! -s $host/host/Cargo.toml || ! -s $host/Cargo.toml ]]; then
    echo "Cannot build practitioner models: missing installed host at $host" >&2
    exit 1
fi
git -C workers/workbench/engine ls-files -z -- . | while IFS= read -r -d '' path; do
    case "$path" in
        Cargo.toml|Cargo.lock) cmp "workers/workbench/runtime/$path" "$host/$path" ;;
        *) cmp "workers/workbench/engine/$path" "$host/$path" ;;
    esac
done
cargo metadata --locked --format-version 1 --no-deps --manifest-path "$host/Cargo.toml" |
    jq -e 'any(.packages[]; .name == "solverforge-workbench-host")'
