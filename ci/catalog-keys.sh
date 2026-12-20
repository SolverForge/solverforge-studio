#!/usr/bin/env bash
# Exercise actual Qt key events on the staged Linux desktop and its stock models.
set -euo pipefail
app=${1:-$PWD/target/debug/studio}
sandbox=$(mktemp -d)
cleanup() {
    if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" || true; fi
    rm -rf "$sandbox"
}
trap cleanup EXIT
libdir=$("${QMAKE:-qmake6}" -query QT_INSTALL_LIBS)
export PKG_CONFIG_PATH="$libdir/pkgconfig:${PKG_CONFIG_PATH:-}"
# shellcheck disable=SC2046
"${CXX:-c++}" -std=c++17 -shared -fPIC -o "$sandbox/keys.so" apps/studio/cpp/catalog_keys_test.cpp \
    apps/studio/cpp/schedule_test.cpp apps/studio/cpp/volume_test.cpp $(pkg-config --cflags --libs Qt6Quick Qt6Test)
mkdir -p "$sandbox/data/ipc"
socket="$sandbox/data/ipc/service.sock"
"$(dirname "$app")/studio-service" --data-dir "$sandbox/data" --socket "$socket" &
pid=$!
for _ in {1..100}; do [[ -S $socket ]] && break; sleep .05; done
test -S "$socket"
timeout 40 env QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Routes LD_PRELOAD="$sandbox/keys.so" \
    "$app" --data-dir "$sandbox/data" 2>&1 | tee "$sandbox/result"
grep -q 'Route gaps ok' "$sandbox/result"
for key in Return Enter Space; do
    timeout 40 env QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= \
        HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY="$key" LD_PRELOAD="$sandbox/keys.so" \
        "$app" --data-dir "$sandbox/data" 2>&1 | tee "$sandbox/result"
    grep -q "Escape, Tab, $key opened" "$sandbox/result"
done
mkdir "$sandbox/map-project"
cp docs/studio/case/load.lp "$sandbox/map-project/"
timeout 40 env QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Map LD_PRELOAD="$sandbox/keys.so" \
    "$app" --data-dir "$sandbox/data" --project "$sandbox/map-project" 2>&1 | tee "$sandbox/result"
grep -q 'Map styles ok' "$sandbox/result"
mkdir "$sandbox/load"
cp docs/studio/case/load.lp "$sandbox/load/"
timeout 40 env QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Load LD_PRELOAD="$sandbox/keys.so" \
    "$app" --data-dir "$sandbox/data" --project "$sandbox/load" 2>&1 | tee "$sandbox/result"
grep -q 'Tab and arrows selected C-100, C-101, C-100 in 3D' "$sandbox/result"
for width in 1280 1440 1920; do
    for scale in 1 1.5 2; do
        timeout 60 env QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= \
            HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Volume LD_PRELOAD="$sandbox/keys.so" \
            STUDIO_TEST_WIDTH="$width" QT_SCALE_FACTOR="$scale" "$app" --data-dir "$sandbox/data" 2>&1 | tee "$sandbox/result"
        grep -q 'Volume 1000' "$sandbox/result"
        timeout 40 env QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software QT_QPA_PLATFORMTHEME= \
            HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Schedule LD_PRELOAD="$sandbox/keys.so" \
            STUDIO_TEST_WIDTH="$width" QT_SCALE_FACTOR="$scale" "$app" --data-dir "$sandbox/data" 2>&1 | tee "$sandbox/result"
        grep -q 'Schedule arrows and board Fill passed' "$sandbox/result"
    done
done
