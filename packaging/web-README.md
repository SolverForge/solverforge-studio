# SolverForge Studio · Web (Linux x86-64)

From this directory, run `docker load -i image.tar` and `bash run.sh`.
For Podman use `podman load -i image.tar` and `CONTAINER_RUNTIME=podman bash run.sh`.
Open http://127.0.0.1:8087/ as `studio`. The launcher prints the location of
your password file. Keep this single-owner workspace on loopback. Pi runs
inside it and can change project copies. Never mount your home or Docker socket.
See [the browser guide](source/studio/apps/studio/web/README.md) for storage,
provider setup and security. Stop with Ctrl+C. The named volume survives.

## Source and licenses

The WebAssembly client combines Studio with Qt 6.11.3 under the
[GNU GPL version 3](licenses/GPL-3.0-only.txt), without warranty. Studio’s own
source remains Apache-2.0; see `licenses/NOTICE` and `licenses/LICENSE`.
The native tools are separate programs. Their notices are in `licenses/`
and the image (Pi, the modeling toolkit and Debian package documentation).

`source/commit` identifies the Studio snapshot under `source/studio`.
`source/qt` contains the Qt sources and notices. `source/crates` contains
Cargo source archives (gzip tar files) for the browser dependency tree.
To rebuild or modify the client, follow the browser guide from `source/studio`
using `make web-instruments`. The `web` job in `.github/workflows/distribution.yml`
records the exact SDK installation commands. You can point `QT_WASM` at a
modified single-threaded Qt built with the same Emscripten version. Run
`make web-image` to package your changes and `make web-run` from the source
directory to use that local image instead of the release.
