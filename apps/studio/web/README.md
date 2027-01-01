# Browser instrument test

This target loads Studio’s `CapacityVolume` and `LoadSurface` with a synthetic
1,000-crate load. It exercises rendering and selection only. It has no project
service, agent or solver connection. Do not publish this test image.

On Linux, use Rust 1.98.1 with the `wasm32-unknown-emscripten` standard library,
Emscripten 4.0.7, CMake 3.24 or newer, Ninja, and Qt 6.11.3 with matching
`gcc_64` host tools and `wasm_singlethread` target libraries. From the repo root:

```sh
source /path/to/emsdk/emsdk_env.sh
export QT_WASM=/path/to/Qt/6.11.3/wasm_singlethread
export QT_HOST_PATH=/path/to/Qt/6.11.3/gcc_64
make web-instruments
cargo build --locked -p studio-web
out=${CARGO_TARGET_DIR:-target}
"$out/debug/studio-web" "$out/web/site"
```

In another terminal, run `bash ci/web-assets.sh` with the same target directory.
Open <http://127.0.0.1:8087/> in a WebGL 2 browser. Click a crate. Check that
it is highlighted and the console reports `studio: picked Truck Crate-` followed
by its index. Drag to rotate and confirm the selection follows the crate.
The static server listens on loopback by default. It hashes the runtime files
at launch and serves only these files, with precompressed gzip alternatives.
Stop it before rebuilding the site. Restart it to get a new bundle URL.

## Local container

Instead of starting the host directly, build the local test image from the same
Linux shell. The Dockerfile uses a pinned Debian runtime. The Rust executable
is built on the host for the same architecture and must be compatible with
Debian trixie’s glibc. For rootless Podman use `CONTAINER_RUNTIME=podman make
web-image` and `podman run`.

```sh
make web-image
docker run --rm --read-only --cap-drop=ALL --security-opt=no-new-privileges \
    -p 127.0.0.1:8087:8080 localhost/studio-web:instruments
```

Run the same `bash ci/web-assets.sh` and browser checks. Before tagging the
image, the build starts the pinned Pi runtime without networking and checks
that Studio can open a private RPC session and find the bundled modeling
skill. Pi then runs the bundled SolverForge CLI and reads the Studio service
catalog from inside the container. To repeat the check without starting HTTP:

```sh
docker run --rm --network=none --read-only --tmpfs /tmp:rw,nosuid,nodev,size=128m \
    --cap-drop=ALL --security-opt=no-new-privileges localhost/studio-web:instruments --check-pi
```

This checks the harness, not a model provider. Pi is the web harness; no
Hermes gateway is needed. The instrument page cannot send prompts or access
project data. The same image bundles the native service, model engine, sample,
HiGHS and judge. `bash ci/web-runtime.sh` repeats the offline catalog and
sample repair checks using the CLI available to Pi. It requires `jq` on the
host. It does not qualify queued solves, custom builds or provider access.

## Build and distribution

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
