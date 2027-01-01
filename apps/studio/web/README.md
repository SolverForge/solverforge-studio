# SolverForge Studio in a browser

One container serves a private workspace on the local machine. The browser
runs the same Qt Quick `Main.qml`, instruments and Rust view models as the
desktop, compiled to WebAssembly. Rendering and selection stay in the tab.
The project service, SolverForge, HiGHS, independent judge and Pi run natively
in the container. No Hermes gateway or separate server installation is needed.
The tab needs the container while it is open. It is not an offline static site.

## Start a release

On Linux x86-64, verify the `web-x86_64.tar.gz` download against the signed
`SHA256SUMS`, extract it and enter the extracted directory. Run
`docker load -i image.tar` and `bash run.sh`. See the bundled
[instructions](../../../packaging/web-README.md) for Podman and source details.

## Build and start

Use the [native Linux build prerequisites](../../../docs/studio/installation.md),
Docker or rootless Podman with cgroup v2 PID limits, curl, jq, OpenSSL and gzip.
The host-built binaries must run on Debian trixie (same architecture and
compatible glibc). Use Rust 1.98.1 with `wasm32-unknown-emscripten`, Emscripten
4.0.7, CMake 3.24+, Ninja and both Qt 6.11.3 kits below. From the repository root:

```sh
source /path/to/emsdk/emsdk_env.sh
export QT_WASM=/path/to/Qt/6.11.3/wasm_singlethread
export QT_HOST_PATH=/path/to/Qt/6.11.3/gcc_64
# For rootless Podman: export CONTAINER_RUNTIME=podman
make web-image
make web-run
```

Open <http://127.0.0.1:8087/> in a WebGL 2 browser. Sign in as `studio` with
the password in the file named by the launcher. Keep the file private. The
launcher creates it once under `$XDG_STATE_HOME/solverforge-studio-web/`
(default `~/.local/state/solverforge-studio-web/`). To rotate it, stop the
container, move the file out of that directory, then run `make web-run` again.

- Open the van loading sample to inspect, preview, discard or apply a change.
  Workbench can solve and check plans without any provider account.
- To use chat, open **Settings → Connections → Pi**, enter your provider and
  API key there and reconnect. Inference uses the selected provider. The
  bundled Pi runs inside this workspace and can use the modeling tools.
- Ctrl+O uploads a **copy** of a directory. Choose only project files you trust
  and intend to share with Pi. Studio copies up to 512 files and 10 MiB total:
  JSON, LP, MPS, TOML, Rust, Markdown, TXT, CSV, SOL and lock files. It skips
  hidden paths, `target`, `node_modules` and common credential filenames. This
  is not a secret scanner. Use a clean export. Downloads use the browser's save
  location. Extract the source archive before following `dispatch-kit/MODEL.md`.
- Stop with Ctrl+C. `make web-run` reuses the named `solverforge-studio-web`
  volume. Set `STUDIO_WEB_VOLUME` to a new name for a separate workspace.
  Back up the entire stopped volume, including Pi state, as sensitive data.

## Trust boundary

This is a **single-owner local appliance**. Pi tools have the same access to
workspace data, provider credentials and mounted files as Studio. Do not expose
the port to a network, proxy it as a public service, mount host projects or
share a volume between users. The launcher binds loopback, drops capabilities,
uses a read-only root and sets a 64-process limit required by the worker.
Desktop profiles and data are separate. Browser dialogs cannot open the host
file manager. The image includes Rust and the modeling CLI. Custom builds
can need network access for Cargo dependencies. To exercise compilation in
the disposable image test, set `STUDIO_WEB_CUSTOM=1 STUDIO_WEB_DATA_SIZE=4g`
when running `make web-image`.

Drafts and settings use IndexedDB scoped to the workspace volume. Clearing
site data can erase unsent drafts. Projects and Pi state live on `/data`;
use the directory download action to retrieve changed project files.

## Verification

`make web-image` tags `localhost/studio-web:local` only after verifying the
precompressed assets, starting Pi offline, exercising the native catalog and
sample, testing the HTTP origin and login checks, and running the solve and
Pi session tests in a disposable workspace. The Pi turn uses a loopback test
provider. It does not verify your provider credentials. The fixture is mounted
only during the test. The browser host hashes the UI files at startup and
serves them under an immutable versioned URL. Reopen `/` after an upgrade.

For rendering diagnostics alone, run the following instead of `make web-run`:

```sh
make web-instruments
cargo build --locked -p studio-web
out=${CARGO_TARGET_DIR:-target}
"$out/debug/studio-web" "$out/web/site"
```

Run `bash ci/web-assets.sh` in a second shell with the same target directory.
Open the local URL and click one of the 1,000 synthetic crates. The console
reports `studio: picked Truck Crate-` and its index. This diagnostic server
has no project or Pi endpoints. Stop it before running the workspace.

## Build and distribution

Cargo builds the shared CXX-Qt module as a static library. Qt’s CMake toolchain
links the browser entry point and imports the static plugins. The single-thread
build uses `RUST_CXX_NO_EXCEPTIONS` and the target’s default Rust panic strategy.
The generated host tool wrappers live under `target/web`; no SDK edits are needed.
Use a fresh target directory when switching SDKs.

The repository’s Apache-2.0 license and NOTICE remain in place. The browser
binary statically links [Qt WebAssembly](https://doc.qt.io/qt-6/wasm.html#licensing).
The release archive includes the combined client under GPLv3 with its
corresponding source, notices and build instructions.
