#!/usr/bin/env bash
set -euo pipefail
version=$(cargo metadata --locked --format-version 1 --no-deps | jq -er '.packages[] | select(.name == "studio") | .version')
app="$PWD/target/SolverForge Studio.app"
contents="$app/Contents"
icons="$PWD/target/Studio.iconset"
mkdir -p "$contents/MacOS" "$contents/Resources/licenses" "$icons" dist
# The service spawns studio-check (HiGHS loads beside it via
# @loader_path) and the engine from its own directory.
cp target/release/{studio,studio-service,studio-check} target/workbench/solverforge-workbench "$contents/MacOS/"
cp -P target/highs/lib/libhighs*.dylib "$contents/MacOS/"
rm -rf "$contents/Resources/workbench"
bash packaging/model-host.sh "$contents/Resources/workbench"
bash packaging/sample.sh "$contents/Resources/samples"
cp -R apps/studio/fonts/licenses "$contents/Resources/licenses/fonts"
cp LICENSE NOTICE "$contents/Resources/licenses/"
for size in 16 32 128 256 512; do
    cp "apps/studio/assets/brand/icon-$size.png" "$icons/icon_${size}x$size.png"
    if [[ $size != 512 ]]; then
        cp "apps/studio/assets/brand/icon-$((size * 2)).png" "$icons/icon_${size}x$size@2x.png"
    fi
done
iconutil -c icns "$icons" -o "$contents/Resources/Studio.icns"
plist="$contents/Info.plist"
plutil -create xml1 "$plist"
plutil -insert CFBundleIdentifier -string ai.solverforge.studio "$plist"
plutil -insert CFBundleName -string 'SolverForge Studio' "$plist"
plutil -insert CFBundleExecutable -string studio "$plist"
plutil -insert CFBundleIconFile -string Studio.icns "$plist"
plutil -insert CFBundlePackageType -string APPL "$plist"
plutil -insert CFBundleVersion -string "$version" "$plist"
plutil -insert CFBundleShortVersionString -string "$version" "$plist"
macdeployqt "$app" -qmldir="$PWD/apps/studio/qml" -always-overwrite
bash packaging/pi.sh "$contents/MacOS"
bash packaging/modeling.sh "$contents/MacOS"
codesign --force --deep --sign - "$app"
codesign --verify --deep --strict "$app"
unset DYLD_LIBRARY_PATH QML_IMPORT_PATH QML2_IMPORT_PATH QT_PLUGIN_PATH
# macdeployqt ships cocoa only; launch the bundle as a user would.
QT_QPA_PLATFORM=cocoa bash ci/launch.sh "$contents/MacOS/studio"
name="solverforge-studio-$version-macos-$(uname -m).dmg"
hdiutil create -srcfolder "$app" -volname 'SolverForge Studio' -format UDZO -ov "dist/$name"
(cd dist && shasum -a 256 "$name" > "$name.sha256")
