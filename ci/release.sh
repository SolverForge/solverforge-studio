#!/usr/bin/env bash
# One candidate, one set of qualified downloads. Re-enter at any failed stage.
set -euo pipefail
repo=SolverForge/solverforge-studio
fj() { bash ci/release/forgejo.sh "$@"; }
remote() { git ls-remote studio "$1" | cut -f1; }
clean() { test -z "$(git -C "$1" status --porcelain)"; }
: "${FORGEJO_SCRIPTS:?set FORGEJO_SCRIPTS before preparing a release}"
[[ $(git branch --show-current) == master ]]
clean .
exec 9>"$(git rev-parse --git-common-dir)/studio-release.lock"
flock -n 9
if [[ -z ${RELEASE_TAG:-} ]]; then
    if [[ $(git log -1 --format=%s) != "chore(release): $(make -s version)" ]]; then
        base=$(git rev-parse HEAD)
        [[ $(remote refs/heads/master) == "$base" && $(fj master) == "$base" ]]
        bash ci/release/prepare.sh
    fi
    clean .
    sha=$(git rev-parse HEAD)
    [[ $(remote refs/heads/master) == "$sha" ]] || git push studio master
    [[ $(fj master) == "$sha" ]] || fj push master
    tree=$PWD
else
    # Recovery never creates, rewrites or moves the existing tag.
    [[ $RELEASE_TAG =~ ^v[0-9]+\.[0-9]+\.[0-9]+$ ]]
    sha=$(git rev-parse "refs/tags/$RELEASE_TAG^{commit}")
    tree=$(realpath "${RELEASE_TREE:?provide a clean checkout of the tagged source}")
    git merge-base --is-ancestor "$sha" HEAD
    [[ $(remote "refs/tags/$RELEASE_TAG^{}") == "$sha" && $(fj tag "$RELEASE_TAG") == "$sha" ]]
fi
driver=$(git rev-parse HEAD)
check_refs() {
    clean .
    clean "$tree"
    [[ $(git rev-parse HEAD) == "$driver" && $(git -C "$tree" rev-parse HEAD) == "$sha" ]]
    [[ $(remote refs/heads/master) == "$driver" && $(fj master) == "$driver" ]]
}
check_refs
version=$(make -s -C "$tree" --no-print-directory version)
[[ $version =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]]
tag=v$version
[[ ${RELEASE_TAG:-$tag} == "$tag" && $(git log -1 --format=%s "$sha") == "chore(release): $version" ]]
state=$PWD/evidence/release/$sha/$driver
mkdir -p "$state"
printf 'Candidate %s at %s; receipts: %s\n' "$tag" "$sha" "$state"
git show "$sha:CHANGELOG.md" | awk -v heading="[$version]" '/^## / {active=($2==heading); next} active' > "$state/notes"
test -s "$state/notes"
fj development "$driver" "$driver"
for _ in {1..60}; do
    ci=$(gh run list -R "$repo" -w ci.yml -b master -c "$driver" -e push --json databaseId --jq '.[0].databaseId')
    if [[ $ci =~ ^[0-9]+$ ]]; then break; fi
    sleep 10
done
[[ $ci =~ ^[0-9]+$ ]]
gh run watch "$ci" -R "$repo" --exit-status --interval 20
# Local and Forgejo builds share a disk; GitHub can run alongside either.
bash ci/release/github.sh "$sha" "$driver" "$state" &
watcher=$!
trap 'kill "$watcher" 2>/dev/null || true' EXIT
if [[ ! -s $tree/evidence/release/$sha.log.ok ]]; then
    bash ci/release/local.sh "$tree" "$sha"
fi
(cd "$tree" && sha256sum --strict -c "evidence/release/$sha.log.ok")
fj qualify "$sha" "$driver" "$state"
wait "$watcher"
trap - EXIT
bash ci/release/verify.sh "$sha" "$version" "$state"
check_refs
if [[ -z ${RELEASE_TAG:-} ]]; then
    if ! git show-ref --verify --quiet "refs/tags/$tag"; then
        csemver --release-as "$version" --skip bump --skip changelog --skip commit
    fi
    [[ $(git rev-parse "$tag^{}") == "$sha" ]]
    git push studio "refs/tags/$tag"
    fj push "$tag"
fi
[[ $(remote "refs/tags/$tag^{}") == "$sha" && $(fj tag "$tag") == "$sha" ]]
bash ci/release/publish.sh "$sha" "$version" "$state"
