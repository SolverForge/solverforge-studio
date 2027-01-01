# Browser instrument test

This target loads Studio’s `CapacityVolume` and `LoadSurface` with a synthetic
1,000-crate load. It exercises rendering and selection only. It has no project
service, agent or solver connection. Do not publish this debug build.

On Linux, use Rust 1.98.1 with the `wasm32-unknown-emscripten` standard library,
Emscripten 4.0.7, CMake 3.24 or newer, Ninja, and Qt 6.11.3 with matching
`gcc_64` host tools and `wasm_singlethread` target libraries. From the repo root:

```sh
source /path/to/emsdk/emsdk_env.sh
export QT_WASM=/path/to/Qt/6.11.3/wasm_singlethread
export QT_HOST_PATH=/path/to/Qt/6.11.3/gcc_64
make web-instruments
podman run --rm --user 1000:1000 --read-only --cap-drop=all \
    --security-opt=no-new-privileges -p 127.0.0.1:8087:8080 \
    -v "${CARGO_TARGET_DIR:-$PWD/target}/web/site:/srv:ro" \
    docker.io/library/caddy@sha256:fc9cbc100585871d18d4e451cca7021785c90a7006087427ae5ceb3e4efe6424 \
    caddy file-server --root /srv --listen :8080
```

Open <http://127.0.0.1:8087/> in a WebGL 2 browser. Click a crate. Check that
it is highlighted and the console reports `studio: picked Truck Crate-` followed
by its index. Drag to rotate and confirm the selection follows the crate.
The static server above is for this local test only.

Cargo builds the shared CXX-Qt module as a static library. Qt’s CMake toolchain
links the browser entry point and imports the static plugins. The single-thread
build uses `RUST_CXX_NO_EXCEPTIONS` and the target’s default Rust panic strategy.
The generated host tool wrappers live under `target/web`; no SDK edits are needed.
Use a fresh target directory when switching SDKs.

The repository’s Apache-2.0 license and NOTICE remain in place. The browser
binary statically links Qt. Before distribution, verify the [Qt WebAssembly
terms](https://doc.qt.io/qt-6/wasm.html#licensing), include all applicable
notices and supply corresponding source and build instructions for a GPLv3
combined distribution, or qualify a commercial Qt build.
