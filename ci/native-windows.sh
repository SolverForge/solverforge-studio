#!/usr/bin/env bash
set -euo pipefail
export PATH="/usr/bin:$HOME/.cargo/bin:/c/Program Files/LLVM/bin:$PATH"
export CARGO_TARGET_DIR HIGHS_LIB_DIR
CARGO_TARGET_DIR="$(cygpath -m "$PWD/target")"
vc=$(cygpath -m "${VCToolsInstallDir:?Run vcvars64.bat first}")
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER="${vc%/}/bin/Hostx64/x64/link.exe"
export CARGO_BUILD_JOBS=3
rustc -vV
cmake --version
mkdir -p target/tools
export PATH="$PWD/target/tools:$PATH"
if ! command -v pkg-config >/dev/null; then
    curl -fsSL --retry 3 https://github.com/pkgconf/pkgconf/releases/download/pkgconf-3.0.11/pkgconf-x64-3.0.11.msi -o target/pkg.msi
    printf '%s  target/pkg.msi\n' ea99c87ab4a3dd8799d47ef196f66ca57d274ec4f49b25d2f48b7c9d9df0eb96 | sha256sum -c -
    MSYS2_ARG_CONV_EXCL='*' msiexec.exe /a "$(cygpath -w "$PWD/target/pkg.msi")" /qn TARGETDIR="$(cygpath -w "$PWD/target/pkgconf")"
    pkg=$(find target/pkgconf -iname pkgconf.exe -print -quit)
    test -n "$pkg"
    cp "$(dirname "$pkg")"/*.dll target/tools/ 2>/dev/null || true
    cp "$pkg" target/tools/pkg-config.exe
fi
pkg-config --version
if ! command -v jq >/dev/null; then
    curl -fsSL --retry 3 https://github.com/jqlang/jq/releases/download/jq-1.8.1/jq-windows-amd64.exe -o target/tools/jq.exe
    printf '%s  target/tools/jq.exe\n' 23cb60a1354eed6bcc8d9b9735e8c7b388cd1fdcb75726b93bc299ef22dd9334 | sha256sum -c -
fi
bash ci/highs.sh
HIGHS_LIB_DIR="$(cygpath -m "$PWD/target/highs/lib")"
export PKG_CONFIG_PATH="$HIGHS_LIB_DIR/pkgconfig"
export PATH="$PWD/target/highs/bin:$PATH"
cargo build --locked --release -p studio-validation --bin studio-check
bash packaging/model-host.sh target/host-runtime
cargo build --locked --release --manifest-path target/host-runtime/Cargo.toml --target-dir target/model-build -p solverforge-workbench
mkdir -p target/workbench
cp target/model-build/release/solverforge-workbench.exe target/highs/bin/*.dll target/workbench/
cargo test --locked --release -p studio-service --test workbench -- \
    experiment_ budget_spent plan_reports_cost restart_releases restart_recovers \
    runs_are_pinned a_run_that_exceeds --include-ignored --test-threads=1
if [[ ${STUDIO_EVENT:-push} == workflow_dispatch && ${STUDIO_QUALIFY:-false} != true ]]; then exit 0; fi

if ! command -v qmake.exe >/dev/null || [[ $(qmake.exe -query QT_VERSION) != 6.9.3 ]]; then
    python -m venv target/aqt
    target/aqt/Scripts/python -m pip install -q aqtinstall
    target/aqt/Scripts/aqt install-qt windows desktop 6.9.3 win64_msvc2022_64 -O target/Qt
    export PATH="$PWD/target/Qt/6.9.3/msvc2022_64/bin:$PATH"
fi

QMAKE=$(cygpath -m "$(command -v qmake.exe)")
export QMAKE
"$QMAKE" -query QT_VERSION
cargo build --locked --release -p studio -p studio-service
mkdir -p dist
cp target/release/{studio,studio-service,studio-check}.exe target/model-build/release/solverforge-workbench.exe target/highs/bin/*.dll dist/
bash packaging/modeling.sh dist
windeployqt --release --qmldir apps/studio/qml --no-translations dist/studio.exe
if [[ ${STUDIO_EVENT:-push} == workflow_dispatch ]]; then
    # Keep the optional test driver outside the runtime used to make the MSI.
    mkdir -p target/desktop-tests
    (
        cd target/desktop-tests
        # A drive colon splits a Bash PATH entry and lets Git's Unix link win.
        tools=$(cygpath -u "${vc%/}/bin/Hostx64/x64")
        export PATH="$tools:$PATH"
        test "$(command -v link.exe)" = "$tools/link.exe"
        "$QMAKE" ../../apps/studio/cpp/catalog_keys.pro
        nmake.exe
    )
    mkdir -p dist/driver/generic
    cp target/desktop-tests/generic/studio_keys.dll dist/driver/generic/
    cp "$(dirname "$(command -v qmake.exe)")/Qt6Test.dll" dist/driver/
fi
sha256sum dist/*.exe
