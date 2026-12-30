#!/usr/bin/env bash
# Exercise actual Qt key events on the staged desktop and its stock models.
set -euo pipefail
app=${1:-$PWD/target/debug/studio}
# Keep unattended CI displayless. On a real display let Qt select the
# renderer unless the caller explicitly requests the software backend.
export QT_QPA_PLATFORM=${QT_QPA_PLATFORM:-offscreen}
if [[ $QT_QPA_PLATFORM == offscreen && -z ${QT_QUICK_BACKEND+x} ]]; then
    export QT_QUICK_BACKEND=software
fi
export QT_FORCE_STDERR_LOGGING=1 QT_QPA_PLATFORMTHEME='' QSG_INFO=1
printf 'Platform: %s, requested renderer: %s\n' "$QT_QPA_PLATFORM" "${QT_QUICK_BACKEND:-default}"
# Project inputs must not live under a hidden ancestor such as ~/.cache.
mkdir -p target
sandbox=$(mktemp -d "$PWD/target/keys.XXXXXXXX")
export XDG_CACHE_HOME="$sandbox/cache" XDG_DATA_HOME="$sandbox/share"
cleanup() {
    if [[ -n ${pid:-} ]]; then kill "$pid" 2>/dev/null || true; wait "$pid" || true; fi
    rm -rf "$sandbox"
}
trap cleanup EXIT
# A page can load and still draw nothing: a script error is a failure.
no_script_errors() {
    if grep -E 'qml:[0-9]+: (Type|Reference|Range)Error' "$sandbox/all"; then return 1; fi
}
# Set STUDIO_KEYS_PLUGIN to the qmake build directory to exercise the
# installed executable on Windows, where LD_PRELOAD is unavailable.
if [[ -n ${STUDIO_KEYS_PLUGIN:-} ]]; then
    driver=("QT_PLUGIN_PATH=$STUDIO_KEYS_PLUGIN" QT_QPA_GENERIC_PLUGINS=studio_keys)
else
    driver=("LD_PRELOAD=$sandbox/keys.so")
    libdir=$("${QMAKE:-qmake6}" -query QT_INSTALL_LIBS)
    export PKG_CONFIG_PATH="$libdir/pkgconfig:${PKG_CONFIG_PATH:-}"
    # shellcheck disable=SC2046
    "${CXX:-c++}" -std=c++17 -shared -fPIC -o "$sandbox/keys.so" apps/studio/cpp/catalog_keys_test.cpp \
        apps/studio/cpp/schedule_test.cpp apps/studio/cpp/volume_test.cpp $(pkg-config --cflags --libs Qt6Quick Qt6Test)
fi
mkdir -p "$sandbox/data/ipc"
data="$sandbox/data"
socket="$data/ipc/service.sock"
if [[ $app == *.exe ]]; then
    # Use one explicit native spelling for the pipe digest, including when
    # Git Bash inherits OSTYPE from another shell. Named pipes are not -S.
    data=$(cygpath -w "$data")
    socket="$data\\ipc/service.sock"
fi
"$(dirname "$app")/studio-service" --data-dir "$data" --socket "$socket" >"$sandbox/service.log" 2>&1 &
pid=$!
for _ in {1..100}; do
    grep -qs 'studio-service: listening on ' "$sandbox/service.log" && break
    kill -0 "$pid" 2>/dev/null || break
    sleep .05
done
cat "$sandbox/service.log"
grep -q 'studio-service: listening on ' "$sandbox/service.log"
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Pages "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Pages steady across 7 visits' "$sandbox/result"
timeout 60 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Back "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Trace and Back ok' "$sandbox/result"
timeout 100 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Runs "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Repeated on another input by keyboard' "$sandbox/result"
timeout 100 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Menus "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Menus ok' "$sandbox/result"
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Experiments "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Experiment cells ok' "$sandbox/result"
timeout 100 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=FinishedPlan "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Finished roster drawn' "$sandbox/result"
if [[ ${2:-} == qualification ]]; then no_script_errors; exit; fi
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Routes "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Route gaps ok' "$sandbox/result"
for key in Return Enter Space; do
    timeout 40 env \
        HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY="$key" "${driver[@]}" \
        "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
    grep -q "Escape, Tab, $key opened" "$sandbox/result"
done
mkdir "$sandbox/map-project"
cp samples/van-loading/load.lp "$sandbox/map-project/"
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Map "${driver[@]}" \
    "$app" --data-dir "$data" --project "$sandbox/map-project" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Map styles ok' "$sandbox/result"
mkdir "$sandbox/load"
cp samples/van-loading/load.lp{,.mapping.json} "$sandbox/load/"
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Load "${driver[@]}" \
    "$app" --data-dir "$data" --project "$sandbox/load" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Tab and arrows selected C-100, C-101, C-100 in 3D' "$sandbox/result"
mkdir "$sandbox/packing"
cp docs/studio/case/packing.lp{,.mapping.json} "$sandbox/packing/"
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Check "${driver[@]}" \
    "$app" --data-dir "$data" --project "$sandbox/packing" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Check view ok' "$sandbox/result"
# Restart with a directory to restore. Its asynchronous reply must not
# replace Models after the user has already navigated there.
timeout 40 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Return "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'Escape, Tab, Return opened' "$sandbox/result"
for width in 1280 1440 1920; do
    for scale in 1 1.5 2; do
        timeout 60 env \
            HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Volume "${driver[@]}" \
            STUDIO_TEST_WIDTH="$width" QT_SCALE_FACTOR="$scale" "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
        grep -q 'Volume 1000' "$sandbox/result"
        timeout 40 env \
            HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Schedule "${driver[@]}" \
            STUDIO_TEST_WIDTH="$width" QT_SCALE_FACTOR="$scale" "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
        grep -q 'Schedule arrows and board Fill passed' "$sandbox/result"
    done
done
# Size sliders last: they leave the sandbox at 130% text and 150% interface.
# The restart button relaunches the desktop, which must start at 150%.
timeout 60 env \
    HOME="$sandbox" XDG_CONFIG_HOME="$sandbox/config" STUDIO_TEST_KEY=Sizes "${driver[@]}" \
    "$app" --data-dir "$data" 2>&1 | tee "$sandbox/result" | tee -a "$sandbox/all"
grep -q 'interface 150% waits for a restart' "$sandbox/result"
grep -q 'Restart quit the old desktop' "$sandbox/result"
grep -q 'Relaunched at 150 percent' "$sandbox/result"
no_script_errors
