#!/usr/bin/env bash
set -euo pipefail
# Rehearse the same tagless release in an independent object store.
args=(--skip tag)
if [[ -n ${RELEASE_AS:-} ]]; then args+=(--release-as "$RELEASE_AS"); fi
csemver --dry-run "${args[@]}"
clone=$(mktemp -d)
trap 'rm -rf -- "$clone"' EXIT
git clone -q --no-local . "$clone"
(
    cd "$clone"
    csemver "${args[@]}"
    cargo metadata --locked --format-version 1 >/dev/null
    test -z "$(git status --porcelain)"
    version=$(make -s version)
    awk -v version="$version" -f ci/release/notes.awk CHANGELOG.md >/dev/null
    if git show-ref --verify --quiet "refs/tags/v$version"; then exit 1; fi
    before=$(git rev-parse HEAD)
    csemver --release-as "$version" --skip bump --skip changelog --skip commit
    test "$(git rev-parse "v$version^{}")" = "$before"
)
if [[ ${1:-} == rehearse ]]; then exit 0; fi
csemver "${args[@]}"
test "$(git rev-parse 'HEAD^{tree}')" = "$(git -C "$clone" rev-parse 'HEAD^{tree}')"
