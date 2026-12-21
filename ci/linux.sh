#!/usr/bin/env bash
set -euo pipefail
# Keep Cargo outputs beside target/highs: isolated workers resolve HiGHS
# via $ORIGIN/../highs/lib, and staging reads target/release.
export CARGO_TARGET_DIR="$PWD/target"
bash ci/highs.sh
export HIGHS_LIB_DIR="$PWD/target/highs/lib"
export LD_LIBRARY_PATH="$HIGHS_LIB_DIR:${LD_LIBRARY_PATH:-}"
export QMAKE="${QMAKE:-$(command -v qmake6 || command -v qmake)}"
test "$("$QMAKE" -query QT_VERSION)" = 6.9.3
if [[ ${1:-} != package ]]; then
    qt_bins=$("$QMAKE" -query QT_HOST_BINS)
    make check HIGHS_LIB="$HIGHS_LIB_DIR" QMLLINT="$qt_bins/qmllint" QMLTESTRUNNER="$qt_bins/qmltestrunner"
fi
# A desktop theme such as Plasma can request OpenGL on Qt's offscreen platform.
export QT_QPA_PLATFORMTHEME=generic
make package
(cd dist && sha256sum -c ./*.tar.gz.sha256)
d=$(mktemp -d)
tar -xzf dist/*.tar.gz -C "$d"
bash ci/installed-host.sh "$d"/*/share/solverforge-studio/workbench
if [[ ${1:-} != package ]]; then
    bash ci/catalog-keys.sh "$d"/*/bin/studio
fi
# The bundle's workers run on their own: HiGHS resolves beside studio-check,
# and the engine answers without the build tree.
env -u LD_LIBRARY_PATH ldd "$d"/*/bin/studio-check | grep -E "libhighs\.so\.1 => $d/[^/]+/bin/"
env -i "$d"/*/bin/solverforge-workbench --version | grep -q '"event":"version"'
bash ci/install-linux.sh "$d"/*/install.sh
