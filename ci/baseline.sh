#!/usr/bin/env bash
# S00: verify the pinned baseline, not the current upstream branch or plugin.
set -euo pipefail
export LC_ALL=C
pin=e8510a26b783d872fb4356065cf25a6ee8b716cb
ledger=docs/studio/parity/ledger.toml
case_dir=docs/studio/case
revision=$(git rev-parse HEAD)
if [[ -n $(git status --porcelain) ]]; then revision=uncommitted; fi
out=$(pwd)/evidence/$revision/S00
mkdir -p "$out"
run=$(mktemp -d "$out/run.XXXXXXXX")
echo "$run"
src=$(mktemp -d)
trap 'printf "%s\n" "$?" > "$run/exit"; rm -rf "$src"' EXIT
if [[ $# == 0 ]]; then
    curl -fsSL --retry 3 "https://codeload.github.com/blackopsrepl/hermes-solverforge-workbench/tar.gz/$pin" -o "$src/source.tar.gz"
    set -- "$src/source.tar.gz"
fi
printf '62da9bdebd88d2e3fc916611f40b223a42458e87c8c5c589888499e85b28c89b  %s\n' "$1" | sha256sum -c -
tar -xzf "$1" -C "$src" --strip-components=1
grep -Fx "source_revision = \"$pin\"" "$ledger"
cmp LICENSE "$src/LICENSE"
diff -qr --exclude=target "$src/engine" workers/workbench/engine > "$run/engine.diff"
awk -F'"' '/_tool\("solverforge_workbench_/ {print $2}' "$src/schemas.py" | sort > "$run/upstream.tools"
awk -F'"' '/^key = "solverforge_workbench_/ {print $2}' "$ledger" | sort > "$run/studio.tools"
awk -F'"' '/^key = "/ && !/^key = "solverforge_workbench_/ {print $2}' "$ledger" | sort > "$run/behaviors"
awk '/^ *def test_/ {sub(/^.*\//,"",FILENAME); sub(/\(.*/,"",$2); print FILENAME "::" $2}' "$src"/tests/test_*.py | sort > "$run/upstream.tests"
awk -F'"' '/^file = / {f=$2} /^name = "test_/ {print f "::" $2}' "$ledger" | sort > "$run/studio.tests"
diff -u "$run/"{upstream,studio}.tools
diff -u "$run/"{upstream,studio}.tests
test "$(sort -u "$run/studio.tools" | wc -l)" -eq 37
test "$(sort -u "$run/studio.tests" | wc -l)" -eq 78
test "$(sort -u "$run/behaviors" | wc -l)" -eq 15
wc -l "$run/"{studio.tools,studio.tests,behaviors}
for manifest in Cargo.toml workers/workbench/engine/Cargo.toml; do
    cargo metadata --format-version 1 --locked --manifest-path "$manifest" |
        jq -er --arg manifest "$manifest" '.packages | sort_by(.name,.version)[] |
            [$manifest,.name,.version,(.source // "local"),
            (.license // (if .source == null then "Apache-2.0" else error(.name + " missing license") end))] | @tsv'
done > "$run/dependencies.tsv"
make case > "$run/make-case.log" 2>&1
export LD_LIBRARY_PATH=$PWD/target/highs/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}
probe=target/release/studio-capacity-check
"$probe" "$case_dir/load.lp" > "$run/observed.txt"
diff -u "$case_dir/observed.txt" "$run/observed.txt"
awk '/^ van2:/ {sub(/<= 2$/, "<= 1")} {print}' "$case_dir/load.lp" > "$run/restricted.lp"
status=0
"$probe" "$run/restricted.lp" > "$run/negative.log" 2>&1 || status=$?
printf '%s\n' "$status" > "$run/negative.exit"
test "$status" -eq 101
grep -F 'assertion `left == right` failed' "$run/negative.log"
grep -F 'Some(([2, 2], 15))' "$run/negative.log"
sha256sum "$probe" "$case_dir/load.lp" "$ledger" Cargo.lock workers/workbench/engine/Cargo.lock target/highs/lib/libhighs.so > "$run/hashes"
if [[ $revision != uncommitted ]]; then
    test "$(git rev-parse HEAD)" = "$revision" && test -z "$(git status --porcelain)" || exit 1
fi
printf 'Verified baseline at %s\n' "$revision"
