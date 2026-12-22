#!/usr/bin/env bash
# Qt searches the executable directory after the system plugin directory.
# Keep matching system plugins first when the runtime is newer than the SDK.
set -euo pipefail
bundle=${1:?Supply the staged bundle}
qt=${QMAKE:-qmake6}
plugins=$("$qt" -query QT_INSTALL_PLUGINS)
version=$("$qt" -query QT_VERSION)
[[ $version == 6.* && $plugins == /* && -d $plugins ]]
# Qt Quick's software and RHI renderers are in Qt Quick itself. The renderers/
# directory belongs to Qt 3D. Ship the desktop surface integrations instead.
# Newer Qt Base ships one Wayland platform plugin instead of the split pair.
wayland=(platforms/libqwayland-{generic,egl}.so)
if [[ -f $plugins/platforms/libqwayland.so ]]; then
    wayland=(platforms/libqwayland.so)
fi
for plugin in platforms/{libqoffscreen,libqxcb}.so "${wayland[@]}" \
    xcbglintegrations/libqxcb-{egl,glx}-integration.so \
    wayland-shell-integration/libxdg-shell.so \
    wayland-graphics-integration-client/libqt-plugin-wayland-egl.so \
    wayland-decoration-client/libbradient.so; do
    install -Dm755 "$plugins/$plugin" "$bundle/bin/$plugin"
done
mkdir -p "$bundle/licenses/qt"
install -m644 packaging/qt-licenses/*.txt "$bundle/licenses/qt/"
printf '%s\n' "Qt Base and Qt Wayland $version desktop plugins" \
    'Copyright The Qt Company Ltd and other contributors. LGPL-3.0-only.' \
    'These shared objects may be replaced with compatible builds.' \
    "Source: https://download.qt.io/archive/qt/${version%.*}/$version/submodules/" \
    "qtbase-everywhere-src-$version.tar.xz" "qtwayland-everywhere-src-$version.tar.xz" \
    > "$bundle/licenses/qt/NOTICE"
