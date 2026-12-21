#!/usr/bin/env bash
# Build the CLI and stage the entire skill from the same upstream revision.
set -euo pipefail
dest=${1:?Studio executable directory}/modeling
rev=8f0542d0b4c875a2dbb013d8d3baec7734f1ea25 # solverforge-cli v4.4.0
cache=target/toolkit
archive=$cache/cli.tar.gz
mkdir -p "$cache" "$dest"
verify() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | grep -q '^1238e9ea9d677a16a61acf1de66f1911dc3dc653b711f35a56d648812254b231 '
}
work=$(mktemp -d "$cache/stage.XXXXXXXX")
trap 'rm -rf "$work"' EXIT
if ! [[ -f $archive ]] || ! verify "$archive"; then
    curl -fsSL --retry 4 "https://codeload.github.com/SolverForge/solverforge-cli/tar.gz/$rev" -o "$work/download"
    verify "$work/download"
    mv "$work/download" "$archive"
fi
tar -xzf "$archive" --strip-components=1 -C "$work"
# Keep the CLI's dependency graph independent of the Studio workspace.
printf '\n[workspace]\n' >> "$work/Cargo.toml"
target=${2:-}
set --
output=$cache/build
suffix=
case $(uname -s) in MINGW*|MSYS*|CYGWIN*) suffix=.exe ;; esac
if [[ -n $target ]]; then set -- --target "$target"; suffix=.exe; fi
cargo build --manifest-path "$work/Cargo.toml" --locked --release --bin solverforge --target-dir "$output" "$@"
cp "$output/${target:+$target/}release/solverforge$suffix" "$dest/"
cp "$work/LICENSE" "$dest/"
rm -rf "$dest/solverforge-modeling"
cp -R "$work/skills/solverforge-modeling" "$dest/"
test -s "$dest/solverforge-modeling/SKILL.md"
test -s "$dest/solverforge-modeling/references/constraint-patterns.md"
