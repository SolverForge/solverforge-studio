#!/usr/bin/env bash
set -euo pipefail
repo=SolverForge/solverforge-studio
sha=${1:?candidate}
version=${2:?version}
state=${3:?receipts}
id=$(<"$state/github")
signer=$(<"$state/signer")
cd "$state"
if [[ ! -d packages ]]; then
    temp=$(mktemp -d ./download.XXXXXXXX)
    gh run download "$id" -R "$repo" -n qualified -D "$temp"
    mv "$temp" packages
fi
cd packages
base=solverforge-studio-$version
linux=$base-linux-x86_64.tar.gz
win=$base-windows-x86_64
web=$base-web-x86_64.tar.gz
files=("$linux" "$web" "$win.msi" "$win.zip")
checks=("$linux.sha256" "$web.sha256" "$win.sha256")
diff -u <(printf '%s\n' "${files[@]}" "${checks[@]}" SHA256SUMS | LC_ALL=C sort) <(find . -mindepth 1 -printf '%P\n' | LC_ALL=C sort)
for file in *; do [[ -s $file && -f $file && ! -L $file ]]; done
diff -u SHA256SUMS <(printf '# source %s run %s\n' "$sha" "$id"; sha256sum "${files[@]}")
sha256sum --strict -c "${checks[@]}"
for file in *; do
    gh attestation verify "$file" -R "$repo" --signer-workflow "$repo/.github/workflows/distribution.yml" --source-digest "$signer"
done
sha256sum -- * > ../verified
