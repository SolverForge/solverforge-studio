#!/usr/bin/env bash
set -euo pipefail
vc=$(cygpath -m "${VCToolsInstallDir:?Run vcvars64.bat first}")
export PATH="/usr/bin:$PATH"
# Keep the optional test driver outside the runtime used to make the MSI.
mkdir -p target/desktop-tests
(
    cd target/desktop-tests
    # A drive colon splits a Bash PATH entry and lets Git's Unix link win.
    tools=$(cygpath -u "${vc%/}/bin/Hostx64/x64")
    export PATH="$tools:$PATH"
    test "$(command -v link.exe)" = "$tools/link.exe"
    "$QMAKE" ../../apps/studio/cpp/catalog_keys.pro
    nmake.exe
)
# windeployqt ships qwindows only. Keep the matching offscreen platform
# with the driver so an installed SDK cannot mask a missing plugin.
mkdir -p target/driver/generic target/driver/platforms
plugins=$(cygpath -u "$("$QMAKE" -query QT_INSTALL_PLUGINS)")
cp "$plugins/platforms/qoffscreen.dll" target/driver/platforms/
cp target/desktop-tests/generic/studio_keys.dll target/driver/generic/
cp "$(dirname "$(command -v qmake.exe)")/Qt6Test.dll" target/driver/
PATH="$PWD/target/driver:$PATH" QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software \
    STUDIO_KEYS_PLUGIN="$(cygpath -m "$PWD/target/driver")" \
    bash ci/catalog-keys.sh "$PWD/dist/studio.exe" qualification
