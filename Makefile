# SolverForge Studio entry points (PLAN §9, repository discipline).
#   make check       formatting, Clippy, tests, QML lint, the supplied capacity case
#   make acceptance  real flows: the capacity case and the live Hermes gateway
#   make package     the Linux bundle with checksums in dist/

SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c

HIGHS_LIB ?= $(CURDIR)/target/highs/lib
export HIGHS_LIB_DIR := $(HIGHS_LIB)
export PKG_CONFIG_PATH := $(HIGHS_LIB)/pkgconfig:$(PKG_CONFIG_PATH)
export LD_LIBRARY_PATH := $(HIGHS_LIB):$(LD_LIBRARY_PATH)
QMLLINT ?= qmllint6
QML_STAGE := target/qmllint
VERSION := $(shell cargo metadata --locked --format-version 1 --no-deps | jq -r '.packages[] | select(.name == "studio") | .version')
BUNDLE := solverforge-studio-$(VERSION)-linux-$(shell uname -m)

.PHONY: check fmt clippy test qmllint case acceptance windows win-test package

check: fmt clippy test qmllint case

fmt:
	cargo fmt --all -- --check

clippy: $(HIGHS_LIB)/pkgconfig/highs.pc
	cargo clippy --locked --workspace --all-targets -- -D warnings

WORKBENCH_EXE := target/workbench/solverforge-workbench

$(WORKBENCH_EXE):
	cargo build --locked --release --manifest-path workers/workbench/engine/Cargo.toml \
	  --target-dir target/workbench-build -p solverforge-workbench -p solverforge-workbench-testkit
	mkdir -p target/workbench target/debug
	cp target/workbench-build/release/solverforge-workbench $@
	# Upstream's own test model, which the dataset and profile tests run on.
	cp target/workbench-build/release/workbench-testkit target/workbench/
	# A development studio-service finds the engine beside itself, as an
	# installed one does.
	cp $@ target/debug/

# The vendored engine keeps its own workspace and lockfile (solverforge
# 0.31.1 as upstream pinned it); never absorb it into this workspace.
.PHONY: workbench
workbench: $(WORKBENCH_EXE)

test: $(HIGHS_LIB)/pkgconfig/highs.pc $(WORKBENCH_EXE)
	cargo test --locked --workspace
	cargo test --locked -p studio-validation --features seed-capacity-fault --test scenario_a
	cargo test --locked -p dispatch --features seed-capacity-fault --test benchmark
	# The seeded tests leave a fault-seeded worker in target/debug, which the
	# service refuses; put the real one back for the desktop.
	cargo build --locked -p studio-validation --bin studio-dispatch

# Lint the QML against the module the build generated: its qmldir and
# qmltypes, with the sources it names.
qmllint:
	cargo build --locked -p studio
	qmldir=$$( { ls -t target/qml_modules/ai/solverforge/studio/qmldir 2>/dev/null || true; } ; find target/debug/build -name qmldir -path '*ai/solverforge/studio*' 2>/dev/null | while read -r f; do printf '%s %s\n' "$$(stat -c %Y "$$f")" "$$f"; done | sort -rn | cut -d' ' -f2- | head -1); \
	if [ -z "$$qmldir" ]; then \
	  echo "qmldir not produced by the studio build (cxx-qt export missing)" >&2; \
	  find target/debug/build -maxdepth 1 -type d -name 'studio-*' >&2; \
	  exit 1; \
	fi; \
	rm -rf $(QML_STAGE) && mkdir -p $(QML_STAGE)/ai/solverforge/studio; \
	cp "$$qmldir" "$$(dirname "$$qmldir")/plugin.qmltypes" $(QML_STAGE)/ai/solverforge/studio/; \
	ln -s "$(CURDIR)/apps/studio/qml" $(QML_STAGE)/ai/solverforge/studio/qml; \
	$(QMLLINT) --max-warnings 0 -I $(QML_STAGE) apps/studio/qml/*.qml

$(CURDIR)/target/highs/lib/pkgconfig/highs.pc: ci/highs.sh
	bash ci/highs.sh

case: $(HIGHS_LIB)/pkgconfig/highs.pc
	RUSTFLAGS="-L native=$(HIGHS_LIB)" LD_LIBRARY_PATH="$(HIGHS_LIB)" \
	  cargo run --locked --release -q -p studio-capacity-check -- docs/studio/case/load.lp \
	  | diff - docs/studio/case/observed.txt

acceptance: case
	cargo test --locked -p studio-agent --test live_gateway -- --ignored --test-threads 1
	cargo test --locked -p studio-service --test ipc
	cargo test --locked -p studio-service --test workbench
	# Custom models: generated engines built with cargo, one at a time.
	cargo test --locked -p studio-service --test custom -- --include-ignored --test-threads 1
	# Imports this machine's Workbench plugin database, when it has one, into a scratch service.
	cargo test --locked -p studio-service --test import -- --include-ignored

# Windows build from Linux (PLAN §9 S01b, exercised under Wine). Needs:
#   rustup target add x86_64-pc-windows-gnullvm
#   Qt 6.9.1 win64_llvm_mingw under ~/tools/qt-windows (aqtinstall)
#   llvm-mingw under ~/tools/llvm-mingw (must be on PATH)
#   QMAKE pointing at the wrapper that applies the cross qt.conf
WINE ?= wine
WIN_QT ?= $(HOME)/tools/qt-windows/6.9.1/llvm-mingw_64
WIN_TOOLS ?= $(HOME)/tools/llvm-mingw/llvm-mingw-20231128-ucrt-ubuntu-20.04-x86_64/bin

windows: target/win-qmake
	PATH="$(WIN_TOOLS):$(PATH)" QMAKE="$(CURDIR)/target/win-qmake" \
	  cargo build --locked --target x86_64-pc-windows-gnullvm -p studio -p studio-service
	cp $(WIN_QT)/bin/libc++.dll $(WIN_QT)/bin/libunwind.dll \
	  target/x86_64-pc-windows-gnullvm/debug/
	@echo target/x86_64-pc-windows-gnullvm/debug/studio.exe

# The Windows Qt's qmake is a Windows binary; the Linux qmake with a target
# qt.conf answers the same queries. Host tools stay Linux; rcc strips zstd
# because the Windows Qt has no zstd resource feature.
target/win-qmake: target/win-target_qt.conf
	@mkdir -p target/win-libexec
	@for f in /usr/libexec/qt6/*; do ln -sf "$$f" target/win-libexec/; done
	@rm -f target/win-libexec/rcc
	@printf '#!/bin/sh\nexec /usr/libexec/qt6/rcc --no-zstd "$$@"\n' > target/win-libexec/rcc
	@chmod +x target/win-libexec/rcc
	@printf '#!/bin/sh\nexec /usr/bin/qmake6 -qtconf $(CURDIR)/target/win-target_qt.conf "$$@"\n' > $@
	@chmod +x $@

target/win-target_qt.conf: Makefile
	@mkdir -p target
	@printf '[Paths]\nPrefix=%s\nHostPrefix=/\nHostBinaries=lib64/qt6/bin\nHostLibraryExecutables=%s\nHostData=lib64/qt6\nSysroot=\nTargetSpec=win32-clang-g++\nHostSpec=linux-g++\n' \
	  "$(WIN_QT)" "$(CURDIR)/target/win-libexec" > $@

win-test: windows
	cp $(WIN_QT)/bin/libunwind.dll target/x86_64-pc-windows-gnullvm/debug/deps/
	PATH="$(WIN_TOOLS):$(PATH)" QMAKE="$(CURDIR)/target/win-qmake" \
	  CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUNNER="$(WINE)" \
	  cargo test --locked --target x86_64-pc-windows-gnullvm -p studio-service --test ipc

.PHONY: msi
msi:
	bash packaging/windows/msi.sh "$(WIN_STAGE)"

# The service spawns studio-dispatch (HiGHS loads beside it via $$ORIGIN)
# and the vendored Workbench engine from its own directory.
package: $(WORKBENCH_EXE)
	cargo build --locked --release -p studio -p studio-service
	cargo build --locked --release -p studio-validation --bin studio-dispatch
	rm -rf dist/$(BUNDLE) && mkdir -p dist/$(BUNDLE)/bin dist/$(BUNDLE)/licenses/fonts
	install -m 0755 target/release/studio target/release/studio-service target/release/studio-dispatch $(WORKBENCH_EXE) dist/$(BUNDLE)/bin/
	cp -P $(HIGHS_LIB)/libhighs.so* dist/$(BUNDLE)/bin/
	install -m 0644 apps/studio/fonts/licenses/*.txt dist/$(BUNDLE)/licenses/fonts/
	install -m 0644 LICENSE NOTICE dist/$(BUNDLE)/licenses/
	cd dist && tar --owner=0 --group=0 --sort=name -czf $(BUNDLE).tar.gz $(BUNDLE) \
	  && sha256sum $(BUNDLE).tar.gz > $(BUNDLE).tar.gz.sha256
	@echo "dist/$(BUNDLE).tar.gz"
