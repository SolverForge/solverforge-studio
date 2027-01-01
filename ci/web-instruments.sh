#!/usr/bin/env bash
# Build the browser instrument test, without changing either Qt installation.
set -euo pipefail
: "${QT_WASM:?Set QT_WASM to the Qt 6.11.3 wasm_singlethread prefix}"
qt=$(realpath "$QT_WASM")
host=$(realpath "${QT_HOST_PATH:-$qt/../gcc_64}")
target=wasm32-unknown-emscripten
out=$(realpath -m "${CARGO_TARGET_DIR:-target}/web")
mkdir -p "$out/libexec"
if [[ $(emcc -dumpversion) != 4.0.7 ]]; then
    echo 'Activate emsdk 4.0.7 before building Qt 6.11.3' >&2
    exit 1
fi

# The host rcc defaults to zstd, which is absent from the WASM QtCore.
for tool in "$host"/libexec/*; do
    [[ ${tool##*/} == rcc ]] || ln -sfn "$tool" "$out/libexec/"
done
printf '#!/bin/sh\nexec "%s/libexec/rcc" --no-zstd "$@"\n' "$host" >"$out/libexec/rcc"
printf '[Paths]\nPrefix=%s\nHostPrefix=%s\nHostLibraryExecutables=%s/libexec\nHostData=%s\nTargetSpec=wasm-emscripten\n' \
    "$qt" "$host" "$out" "$qt" >"$out/qt.conf"
printf '#!/bin/sh\nexec "%s/bin/qmake" -qtconf "%s/qt.conf" "$@"\n' "$host" "$out" >"$out/qmake"
chmod +x "$out/qmake" "$out/libexec/rcc"
export QMAKE="$out/qmake"
export CXXFLAGS_wasm32_unknown_emscripten=-DRUST_CXX_NO_EXCEPTIONS
cargo rustc --release --locked -p studio --lib --crate-type staticlib --target "$target" --target-dir "$out"
cmake -S apps/studio/web -B "$out/instruments" -GNinja \
    -DCMAKE_TOOLCHAIN_FILE="$qt/lib/cmake/Qt6/qt.toolchain.cmake" \
    -DQT_HOST_PATH="$host" -DCMAKE_BUILD_TYPE=Release \
    -DSTUDIO_ARCHIVE="$out/$target/release/libstudio.a"
cmake --build "$out/instruments"

# Only serve the runtime files, never the build tree or host-tool symlinks.
mkdir -p "$out/site"
install -m 644 apps/studio/assets/brand/studio.ico "$out/site/favicon.ico"
install -m 644 "$out/instruments/instruments.html" "$out/site/index.html"
install -m 644 "$out/instruments/"{instruments.js,instruments.wasm,qtlogo.svg,qtloader.js} "$out/site/"
for asset in "$out/site/"{instruments.js,instruments.wasm,qtloader.js,qtlogo.svg,index.html,favicon.ico}; do
    gzip -n -6 -c "$asset" >"$asset.gz"
done
