# Install and update Studio

[Studio](../../README.md) runs locally. Back up your projects before switching versions.

## Install

Download the package for your platform and its checksum from
[GitHub Releases](https://github.com/SolverForge/solverforge-studio/releases).
For `master`, [build from source](#build-from-source).

Verify the signed provenance of each download with `gh attestation verify FILE
-R SolverForge/solverforge-studio --signer-workflow SolverForge/solverforge-studio/.github/workflows/distribution.yml`.
The signed `SHA256SUMS` records the source commit and qualification run. Check
that commit against the release tag. The workflow revision can be newer than
the source when recovering an existing tag. These are detached signatures,
not Windows Authenticode.

- Windows: `windows` holds an MSI installer and a portable ZIP. The MSI adds a
  Start menu entry and uninstalls cleanly, leaving your projects in place.

- Linux: unpack the `linux` tarball and run `./install.sh` inside the extracted
  folder. Open **SolverForge Studio** from your applications menu. For a
  portable launch, run `bin/studio` instead. Both require Qt 6.9 or newer
  with Qt Quick and the libraries for your display server. The bundle includes
  X11 and Wayland plugins, their graphics integrations and an offscreen plugin.
  Qt can use matching system plugins first. For source builds, install the Qt
  Wayland client plugins alongside Qt Base before running `make package`.

On Linux, verify the archive beside its downloaded `.sha256` file before
extracting it. For example, on x86-64:

```sh
sha256sum -c solverforge-studio-*-linux-x86_64.tar.gz.sha256
```

Inside the extracted directory, `sha256sum --strict --quiet -c SHA256SUMS`
checks the individual files. The installer checks the copied files before
switching builds. A missing or damaged file leaves the active build in place.

## Windows

In Git Bash, from the folder containing the
MSI, ZIP and `.sha256` file, run `sha256sum --strict -c *.sha256`. Both
files must report `OK`. To inspect a portable copy, extract the ZIP into
an empty folder and run `sha256sum --strict --quiet -c SHA256SUMS` there.
The same manifest is in `C:\Program Files\SolverForge Studio` after MSI
installation. Checksums detect damaged files; they do not prove who signed them.

For a machine-wide install, open the MSI and launch **SolverForge Studio**
from Start. Before upgrading, finish all jobs, close Studio, stop its project
service and back up `%LOCALAPPDATA%\SolverForge\Studio` and your project
folders. Run the newer MSI. To return to an earlier version, uninstall the
newer version first, install the older MSI and restore a compatible backup.
Keep the newer data separately. Never replace a live database.

The MSI refuses an in-place downgrade. If you see error 1603, check the
installer log for the reason before removing anything. A portable launch
does not isolate your data. From the extracted directory, use a **new**
directory for a trial run, for example in PowerShell:

```powershell
.\studio.exe --data-dir (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))
```

In a virtual machine without a GPU, Studio falls back to Qt's software
renderer. Large 3D loads are slower there; everything else behaves the same.
An explicit `QSG_RHI_BACKEND` setting always wins.

## Back up and roll back on Linux

Schema 51 keeps input revisions. On upgrade each surviving dataset starts at
revision 1. An old run with no provable link keeps its recorded input hash;
its source revision is unknown. A historical copy may identify the parent
without identifying which revision it used. Retain the pre-upgrade backup and
matching application together. Restore to a separate directory after new writes.

Before an upgrade, back up the entire Studio data folder. On Linux the
default is `$XDG_DATA_HOME/solverforge-studio` or, if `XDG_DATA_HOME` is
unset, `~/.local/share/solverforge-studio`. Wait for jobs to finish and
stop the project service before copying it. The database refers to files
in that folder, so copying `service.db` alone loses the saved plans.

To update on Linux, close Studio and run `./install.sh` from the new bundle.
To switch back, close Studio and run
`~/.local/opt/solverforge-studio/current/install.sh rollback`. This switches
the application binaries only. It leaves projects and the database in place.

If the older build refuses the database version, reopen it with the newer
build. To inspect your backup with the older build, make a working copy and
start `bin/studio --data-dir /path/to/copy`. Keep the original folder intact.

On Linux, keep the `bin` and `share` folders together. The service uses the
host sources under `share` to build custom models. To check a download before
unpacking it, run `sha256sum -c *.tar.gz.sha256` in the download folder.

## Build from source

On Linux, install a current stable Rust toolchain with rustfmt and Clippy,
Qt 6.9 with Qt Quick and its development tools, CMake, a C++ compiler,
libclang, pkg-config, Make, Git, Bash, curl, jq and SQLite. The
[distribution workflow](../../.github/workflows/distribution.yml) lists the system packages.
Use `QMAKE=/usr/bin/qmake6` if your default qmake points at another Qt installation.

On Arch Linux and Omarchy, `qt6-base` and `qt6-declarative` provide the Qt
libraries and QML tools. Make queries `qmake6` for the tools directory, so
you don't need to add `/usr/lib/qt6/bin` to `PATH`.

```bash
git clone https://github.com/SolverForge/solverforge-studio.git
cd solverforge-studio
bash ci/highs.sh      # builds HiGHS 1.12.0 into target/highs
make check            # formatting, lints and tests
make run              # builds and starts Studio
make install          # installs that build for you, with a menu entry
```

`make` alone lists every target. `make rollback` returns to the build you
had before the last `make install`.

On Linux, `make acceptance` also exercises memory limits, CPU affinity and
the saved parent optimizer. It needs a systemd user manager and two CPUs.
`make acceptance-gateway` runs the sign-in and image skill tests in a
temporary home and private D-Bus session. It needs a non-loopback IPv4 route,
`ip`, `jq`, `dbus-run-session`, `gnome-keyring-daemon`, `secret-tool` and
the Hermes CLI. Set `HERMES_CLI` to the installed runtime executable if the
launcher normally selects an environment from your home directory.

To build and verify a Linux archive from the same checkout:

```bash
(
  set -euo pipefail
  make package
  version=$(cargo metadata --no-deps --format-version 1 | jq -er '.packages[] | select(.name=="studio") | .version')
  cd dist
  archive=solverforge-studio-$version-linux-$(uname -m).tar.gz
  sha256sum -c "$archive.sha256"
  tar -xzf "$archive"
  "${archive%.tar.gz}/install.sh"
)
```

The installer adds Studio to your applications menu for the current user.

`make msi WIN_STAGE=<dir>` builds the Windows installer from a deployed
Windows tree. The experimental macOS packaging script, `bash packaging/macos.sh`,
is for local builds only. Releases cover Linux and Windows.

## How it fits together

<p align="center">
  <img src="../../assets/studio-architecture.svg" alt="Studio architecture: the Qt Quick desktop and gateway client above the project service, which owns the SQLite history and artifact store and spawns the studio-check worker; the worker drives pinned HiGHS and the generated SolverForge model while the independent judge recounts the business rules from the assignments" width="800">
</p>

A small per-user service owns every project. It keeps an immutable history of
revisions over content-addressed files, and the desktop and the agent both go
through it. Checking runs in a separate worker process with a time limit: it
gets the exact stored formulation and answers with a report. The judge lives
next to the worker and checks the decisions without calling either solver's score function.

- `apps/studio`: the desktop app, Qt Quick over a CXX-Qt bridge.
- `crates/service`: the project service, with SQLite history, stored
  artifacts, replayable events and per-user IPC (a Unix socket, or a named pipe
  limited to the current user on Windows).
- `crates/validation`: the judge, the mapping from business IDs to LP
  variables and rows, and the `studio-check` worker.
- `workers/highs`: a safe Rust wrapper over HiGHS 1.12.0.
- `samples/van-loading/optimizer`: the dispatch model, generated with the
  SolverForge CLI. SolverForge does all construction and search.
- `engine/` builds the model engine shipped beside the service. `host/` runs
  the four stock models in `models/` and user models, reports search phases
  and move counts, and supplies road paths and gaps for the map. The source
  workspace under `share/solverforge-studio/workbench` supports local builds.
  Reinstall the bundle if its executable is missing.
- `crates/agent`: the Hermes gateway client and local Pi sessions, including recovery.

Contributors and coding agents start with [AGENTS.md](../../AGENTS.md) for the
engineering rules and [WIREFRAME.md](../../WIREFRAME.md) for the public API of each
crate. See [service contracts](../../WIREFRAME.md#service-contracts) for ownership,
write receipts and recovery.
