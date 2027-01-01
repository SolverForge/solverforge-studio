#!/usr/bin/env bash
# Called with the immutable ID that passed the workspace checks.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
image=${1:?tested image ID}
version=$(make -s --no-print-directory version)
name=solverforge-studio-$version-web-x86_64
ref=localhost/studio-web:$version
sha=$(git rev-parse HEAD)
[[ $("$runtime" image inspect --format '{{.Os}}/{{.Architecture}}' "$image") == linux/amd64 ]]
mkdir -p dist target/web/qt-source
work=$(mktemp -d target/web/package.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
bundle=$work/$name
src=$bundle/source
mkdir -p "$src/qt" "$src/crates" "$bundle/licenses"
git archive --prefix=studio/ "$sha" | tar -xf - -C "$src"
printf '%s\n' "$sha" > "$src/commit"
cp LICENSE NOTICE packaging/qt-licenses/*.txt apps/studio/fonts/licenses/*.txt packaging/pi-LICENSE "$bundle/licenses/"
cp apps/studio/assets/icons/LICENSE "$bundle/licenses/icons-LICENSE"
cp target/highs/src/LICENSE.txt "$bundle/licenses/HiGHS-LICENSE"
bash ci/licenses.sh "$bundle/licenses/dependencies.tsv"
cp packaging/web-README.md "$bundle/README.md"
cp packaging/web-run.sh "$bundle/run.sh"
printf '%s\n' "$ref" > "$bundle/image.ref"
# Include the sources of the statically linked browser client, including build tools.
while read -r hash file; do
    cache=target/web/qt-source/$file
    if ! printf '%s  %s\n' "$hash" "$cache" | sha256sum --status -c -; then
        curl --retry 4 -fsSL "https://download.qt.io/archive/qt/6.11/6.11.3/submodules/$file" -o "$cache"
    fi
    cp "$cache" "$src/qt/"
done < packaging/web-qt.sha256
(cd "$src/qt" && sha256sum --strict -c ../studio/packaging/web-qt.sha256)
cargo tree --locked -p studio --target wasm32-unknown-emscripten -e normal,build --prefix none --format '{p}' |
    awk '$3 !~ /^\(\// {print $1 "-" substr($2,2) ".crate"}' | LC_ALL=C sort -u > "$work/crates"
awk -F '"' '/^name = / {name=$2} /^version = "/ {version=$2} /^checksum = / {print $2 "  " name "-" version ".crate"}' Cargo.lock > "$work/locked"
while read -r crate; do
    copies=("${CARGO_HOME:-$HOME/.cargo}"/registry/cache/index.crates.io-*/"$crate")
    cp "${copies[0]}" "$src/crates/"
    (cd "$src/crates" && sha256sum "$crate") | grep -Fx -f "$work/locked" >> "$src/crates/SHA256SUMS"
done < "$work/crates"
if "$runtime" image inspect "$ref" >/dev/null 2>&1; then
    echo "Refusing to overwrite $ref; use a clean packaging runner" >&2
    exit 1
fi
"$runtime" tag "$image" "$ref"
"$runtime" save -o "$bundle/image.tar" "$ref"
"$runtime" image rm "$ref"
"$runtime" load -i "$bundle/image.tar"
[[ $("$runtime" image inspect --format '{{.Id}}' "$ref") == $("$runtime" image inspect --format '{{.Id}}' "$image") ]]
"$runtime" run --rm --network=none --read-only --tmpfs /tmp:rw,nosuid,nodev,size=128m \
    --cap-drop=ALL --security-opt=no-new-privileges "$ref" --check-pi
tar -C "$work" -cf - "$name" | gzip -n -3 > "$work/$name.tar.gz"
[[ $(stat -c %s "$work/$name.tar.gz") -lt 2147483648 ]]
tar -C "$work" -dzf "$work/$name.tar.gz"
mv "$work/$name.tar.gz" dist/
(cd dist && sha256sum "$name.tar.gz" > "$name.tar.gz.sha256")
