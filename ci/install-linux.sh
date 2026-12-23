#!/usr/bin/env bash
set -euo pipefail
installer=${1:?Supply the extracted install.sh}
sandbox=$(mktemp -d)
export HOME="$sandbox/test user" XDG_DATA_HOME="$sandbox/menu"
base=$HOME/.local/opt/solverforge-studio
app=$base/current/bin/studio
entry=$XDG_DATA_HOME/applications/ai.solverforge.studio.desktop
"$installer"
grep -Fx "Exec=\"$app\"" "$entry"
test -s "$XDG_DATA_HOME/icons/hicolor/256x256/apps/ai.solverforge.studio.png"
first=$(readlink "$base/current")
stage=$base/current
(cd "$stage" && sha256sum --strict --quiet -c SHA256SUMS)
if [[ ! -s $stage/bin/platforms/libqwayland.so ]]; then
    test -s "$stage/bin/platforms/libqwayland-generic.so"
    test -s "$stage/bin/platforms/libqwayland-egl.so"
fi
for path in bin/platforms/{libqxcb,libqoffscreen}.so \
    bin/wayland-shell-integration/libxdg-shell.so bin/wayland-graphics-integration-client/libqt-plugin-wayland-egl.so \
    bin/xcbglintegrations/libqxcb-glx-integration.so licenses/qt/NOTICE licenses/dependencies.tsv; do
    test -s "$stage/$path"
done
"$installer"
second=$(readlink "$base/current")
test "$first" != "$second"
"$base/current/install.sh" rollback
test "$(readlink "$base/current")" = "$first"
test "$(readlink "$base/previous")" = "$second"
# Reject unsupported options before switching the active build.
if "$installer" install --unsupported 2>"$sandbox/refusal"; then exit 1; fi
test "$(readlink "$base/current")" = "$first"
cp -a "$base/$second" "$sandbox/broken"
printf 'damaged\n' >> "$sandbox/broken/bin/platforms/libqxcb.so"
if "$sandbox/broken/install.sh" >"$sandbox/refusal" 2>&1; then exit 1; fi
grep -Fq 'bin/platforms/libqxcb.so' "$sandbox/refusal"
rm "$sandbox/broken/bin/platforms/libqxcb.so"
if "$sandbox/broken/install.sh" >"$sandbox/refusal" 2>&1; then exit 1; fi
test "$(readlink "$base/current")" = "$first"
test "$(readlink "$base/previous")" = "$second"
# Resolve current to match Qt's canonical library path, even with spaces in HOME.
QT_PLUGIN_PATH="$base/$first/bin" QT_QPA_PLATFORM=offscreen \
    bash ci/launch.sh "$app" "$base/$first/bin/platforms/libqoffscreen.so"
