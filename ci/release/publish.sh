#!/usr/bin/env bash
set -euo pipefail
repo=SolverForge/solverforge-studio
sha=${1:?candidate}
version=${2:?version}
state=${3:?receipts}
tag=v$version
release() {
    gh api --paginate "repos/$repo/releases?per_page=100" | jq -sc --arg tag "$tag" 'add | map(select(.tag_name==$tag)) | if length>1 then error("duplicate releases") else .[0] end'
}
verify_assets() {
    jq -er '.assets[] | select(.state=="uploaded") | "\(.digest|ltrimstr("sha256:"))  \(.name)"' <<<"$1" | LC_ALL=C sort > "$state/remote"
    LC_ALL=C sort "$state/verified" | diff -u - "$state/remote"
}
cd "$state/packages"
sha256sum --strict -c ../verified
[[ $(gh api "repos/$repo/commits/$tag" --jq .sha) == "$sha" ]]
current=$(release)
if [[ $current == null ]]; then
    gh release create "$tag" -R "$repo" --draft --verify-tag --title "SolverForge Studio $version" --notes-file ../notes
    current=$(release)
fi
if jq -e .draft <<<"$current" >/dev/null; then
    while read -r digest file; do
        remote=$(jq -r --arg file "$file" '.assets[]|select(.name==$file)|.digest' <<<"$current")
        if [[ -z $remote ]]; then
            gh release upload "$tag" -R "$repo" "$file"
        elif [[ $remote != sha256:"$digest" ]]; then
            echo "Conflicting draft asset: $file" >&2
            exit 1
        fi
    done < ../verified
    verify_assets "$(release)"
    gh release edit "$tag" -R "$repo" --draft=false --latest
fi
current=$(gh api "repos/$repo/releases/tags/$tag")
verify_assets "$current"
jq -er --arg tag "$tag" 'select(.tag_name==$tag and .draft==false and .prerelease==false) | .html_url' <<<"$current"
