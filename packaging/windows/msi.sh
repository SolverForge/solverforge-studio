#!/usr/bin/env bash
# Package the complete windeployqt tree, including dynamically loaded QML plugins.
set -euo pipefail
root=$(pwd)
version=$(cargo metadata --locked --format-version 1 --no-deps | jq -er '.packages[] | select(.name == "studio") | .version')
name=solverforge-studio-$version-windows-x86_64
mkdir -p dist target
stage=$(mktemp -d "$root/target/msi.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
cp -R "${1:?windeployqt directory}" "$stage/payload"
cp apps/studio/assets/brand/studio.ico "$stage/payload/"
bash packaging/model-host.sh "$stage/payload/workbench"
bash packaging/sample.sh "$stage/payload/samples"
bash packaging/pi.sh "$stage/payload" windows x64
mkdir -p "$stage/payload/licenses"
cp -R apps/studio/fonts/licenses "$stage/payload/licenses/fonts"
cp LICENSE NOTICE "$stage/payload/licenses/"
bash ci/licenses.sh "$stage/payload/licenses/dependencies.tsv"
mkdir -p "$stage/payload/licenses/qt"
cp packaging/qt-licenses/*.txt "$stage/payload/licenses/qt/"
command -v wrestool >/dev/null
wrestool -x -R -t16 "$stage/payload/Qt6Core.dll" > "$stage/core.bin"
read -r signature _ major_minor build_revision < <(od -An -j40 -N16 -tu4 --endian=little "$stage/core.bin")
[[ $signature == $((0xfeef04bd)) && $((major_minor >> 16)) == 6 ]]
qt="6.$((major_minor & 65535)).$((build_revision >> 16))"
printf '%s\n' "Qt $qt shared libraries and plugins" \
    'Copyright The Qt Company Ltd and other contributors. LGPL-3.0-only.' \
    'These libraries may be replaced with compatible builds.' \
    "Source: https://download.qt.io/archive/qt/${qt%.*}/$qt/submodules/" \
    > "$stage/payload/licenses/qt/NOTICE"
cp packaging/windows/Studio.wxs "$stage/"
cd "$stage"
find payload -depth -type d -empty -delete
for file in modeling/solverforge.exe modeling/solverforge-modeling/SKILL.md studio.exe studio-service.exe studio-check.exe solverforge-workbench.exe Qt6Core.dll platforms/qwindows.dll qml/QtQuick/qmldir; do
    test -s "payload/$file" || { echo "Missing $file" >&2; exit 1; }
done
(cd payload && find . -type f ! -path ./SHA256SUMS -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS)
find payload -type f ! -path payload/studio.exe | LC_ALL=C sort | wixl-heat --win64 --prefix payload/ --var var.Source --directory-ref INSTALLDIR --component-group Runtime > runtime.wxs
wixl -a x64 -D Version="$version" -D Source=payload -D Win64=yes -o "$name.msi" Studio.wxs runtime.wxs
# wixl leaves File.Version empty. During costing, Windows then skips the
# incoming versioned components before the old package removes their files.
find payload -type f \( -iname '*.exe' -o -iname '*.dll' \) -print0 |
    while IFS= read -r -d '' file; do
        wrestool -x -R -t16 "$file" > version.bin
        if [[ -s version.bin ]]; then
            # VS_FIXEDFILEINFO starts after the aligned VS_VERSION_INFO key.
            read -r signature _ major_minor build_revision < <(od -An -j40 -N16 -tu4 --endian=little version.bin)
            [[ $signature == $((0xfeef04bd)) ]] || exit 1
            printf '%s\t%d.%d.%d.%d\n' "${file##*/}" "$((major_minor >> 16))" "$((major_minor & 65535))" \
                "$((build_revision >> 16))" "$((build_revision & 65535))"
        fi
    done > versions.tsv
msiinfo export "$name.msi" File > files.tsv
awk -F '\t' 'BEGIN {OFS=FS}
    NR==FNR {if ($1 in versions) exit 1; versions[$1]=$2; next}
    $3 in versions {$5=versions[$3]; delete versions[$3]}
    {print}
    END {if (length(versions)) exit 1}' versions.tsv files.tsv > File.idt
msibuild "$name.msi" -i File.idt
msiinfo export "$name.msi" File | awk -F '\t' '$1=="StudioExe" && $5!="" {found=1} END {exit !found}'
msiextract -C extracted "$name.msi" >/dev/null
installed=$(dirname "$(find extracted -name studio.exe -print -quit)")
diff -qr payload "$installed"
(cd "$installed" && sha256sum --strict --quiet -c SHA256SUMS)
msiinfo export "$name.msi" Shortcut | grep -F 'StudioShortcut'
(cd payload && zip -qr "../$name.zip" .)
sha256sum "$name.msi" "$name.zip" > "$name.sha256"
mv "$name".* "$root/dist/"
