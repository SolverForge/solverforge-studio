# SolverForge Studio · native development and packaging
.DEFAULT_GOAL := help
.ONESHELL:
.NOTPARALLEL:
SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c

HIGHS_LIB ?= $(CURDIR)/target/highs/lib
export HIGHS_LIB_DIR := $(HIGHS_LIB)
export PKG_CONFIG_PATH := $(HIGHS_LIB)/pkgconfig:$(PKG_CONFIG_PATH)
export LD_LIBRARY_PATH := $(HIGHS_LIB):$(LD_LIBRARY_PATH)
# Arch installs Qt tools outside PATH. Prefer the selected Qt's host tools.
qt_tool = $(shell bins=$$("$${QMAKE:-qmake6}" -query QT_HOST_BINS 2>/dev/null) && \
  test -x "$$bins/$(1)" && printf '%s' "$$bins/$(1)" || \
  command -v $(1)6 || command -v $(1) || echo $(1)6)
QMLLINT ?= $(call qt_tool,qmllint)
QMLTESTRUNNER ?= $(call qt_tool,qmltestrunner)
QML_STAGE := target/qmllint
VERSION := $(shell awk '/^version *=/ {gsub(/"/, "", $$3); print $$3; exit}' Cargo.toml)
BUNDLE := solverforge-studio-$(VERSION)-linux-$(shell uname -m)


# Check the recipe's stdout, not make's captured $(shell ...) output.
define palette
if [[ -t 1 && -z $${NO_COLOR+x} ]]; then
  mint=$$'\033[38;2;113;223;190m'; cyan=$$'\033[96m'; red=$$'\033[91m'
  gray=$$'\033[90m'; bold=$$'\033[1m'; reset=$$'\033[0m'
else
  mint= cyan= red= gray= bold= reset=
fi
endef
CHECK := ok
CROSS := fail
ARROW := =>

define BANNER
$(palette)
printf '%s' "$$mint$$bold"
if command -v figlet >/dev/null; then figlet -w 110 -f small 'SolverForge Studio'; else printf 'SolverForge Studio\n'; fi
printf '%s%s  Studio v%s  /  Rust + Qt Quick%s\n\n' "$$reset" "$$gray" '$(VERSION)' "$$reset"
endef

.PHONY: banner help
banner:
ifeq ($(NO_BANNER),)
	@$(BANNER)
endif

define step
$(palette)
printf '%s$(ARROW)  %s%s\n' "$$cyan" '$(1)' "$$reset"
trap 'rc=$$?; if ((rc)); then printf "%s$(CROSS)  $@ (%s)%s\n" "$$red" "$$rc" "$$reset" >&2; else printf "%s$(CHECK)  $@%s\n" "$$mint" "$$reset"; fi' EXIT
endef

help: banner
	@$(palette)
	section() { printf '%s%s%s%s\n' "$$bold" "$$cyan" "$$1" "$$reset"; }
	item() { printf '  %s%-16s%s %s\n' "$$mint" "$$1" "$$reset" "$$2"; }
	section 'Build'
	item build 'Build the desktop, service and workers (debug)'
	item build-release 'Build them optimized'
	item run 'Launch Studio  ARGS="--project /path/to/folder"'
	item workbench 'Stage the pinned engine and test model'
	item install 'Stage and install for this user (~/.local/opt, app menu)'
	item rollback 'Switch back to the previously installed build'
	printf '\n'
	section 'Test'
	item test 'Workspace, engine and seeded-fault tests'
	item test-quick 'Project and agent unit tests (no Qt or HiGHS)'
	item test-unit 'Unit tests in every crate'
	item test-one 'One test  TEST=name'
	item qmltest 'QML component tests'
	item case 'Capacity probe against the expected result'
	item acceptance 'Sandboxed Hermes, IPC, models and import'
	item acceptance-gateway 'Linux gateway sign-in, private wallet and image skill'
	printf '\n'
	section 'Quality'
	item fmt 'Format Rust code'
	item fmt-check 'Check Rust formatting'
	item clippy 'Lint every workspace target, warnings denied'
	item qmllint 'Lint QML against the generated Qt module'
	item lint 'fmt-check, clippy and qmllint'
	item ci-local 'What push and pull request CI runs'
	item check 'The complete local gate'
	printf '\n'
	section 'Distribution'
	item stage 'Build the runnable Linux application in dist/'
	item package 'Build the Linux archive and checksum'
	item windows 'Cross-build for Windows with LLVM-MinGW'
	item web-instruments 'Build the Qt WebAssembly UI and volume test'
	item web-image 'Build and test the local Studio web image'
	item web-run 'Open the private web workspace on port 8087'
	item win-test 'Run Windows IPC tests under Wine'
	item msi 'Create the Windows installer and ZIP  WIN_STAGE=<dir>'
	printf '\n'
	section 'Release'
	item version 'Print the workspace version'
	item bump-dry 'Preview the next csemver release'
	item pre-release 'check, acceptance, package and bump-dry'
	item release 'Qualify, tag and publish Studio (maintainers only)'
	item clean 'Remove build output and dist/'
	printf '\n%sReleases are tagged with csemver on request only; see AGENTS.md.%s\n' "$$gray" "$$reset"

.PHONY: dev-check ci-local check fmt fmt-check lint clippy test test-quick test-unit test-one qmllint case acceptance \
        windows win-test stage install rollback package build-release version bump-dry pre-release release clean

# Fast feedback without Qt, HiGHS or release workers.
dev-check: fmt-check
	@bash ci/release/test-notes.sh
	@$(call step,Lint and test the project and agent crates)
	cargo clippy --locked -p studio-project -p studio-agent --all-targets -- -D warnings
	cargo test --locked -p studio-project -p studio-agent --lib

ci-local: dev-check

check: banner fmt-check clippy test qmllint case
	@$(palette)
	printf '%s$(CHECK)  All Studio checks passed%s\n' "$$mint" "$$reset"

lint: banner fmt-check clippy qmllint
	@$(palette)
	printf '%s$(CHECK)  Lint passed%s\n' "$$mint" "$$reset"

.PHONY: build run
.PHONY: pi-runtime
pi-runtime:
	@bash packaging/pi.sh target/debug
	@bash packaging/modeling.sh target/debug

build: banner $(HIGHS_LIB)/pkgconfig/highs.pc workbench pi-runtime
	@$(call step,Build the desktop / service and workers)
	cargo build --locked -p studio -p studio-service -p studio-validation --bins

build-release: banner $(HIGHS_LIB)/pkgconfig/highs.pc $(WORKBENCH_EXE)
	@$(call step,Build the desktop / service and workers optimized)
	cargo build --locked --release -p studio -p studio-service -p studio-validation --bins

run: build
	@$(call step,Launch Studio)
	target/debug/studio $(ARGS)

fmt: banner
	@$(call step,Format Rust code)
	cargo fmt --all

fmt-check: banner
	@$(call step,Check Rust formatting)
	cargo fmt --all -- --check

clippy: banner $(HIGHS_LIB)/pkgconfig/highs.pc
	@$(call step,Lint all workspace targets)
	cargo clippy --locked --workspace --all-targets -- -D warnings

WORKBENCH_EXE := target/workbench/solverforge-workbench

.PHONY: $(WORKBENCH_EXE)
$(WORKBENCH_EXE): | banner
	cargo build --locked --release --manifest-path engine/Cargo.toml \
	  --target-dir target/workbench-build -p solverforge-workbench -p solverforge-workbench-testkit
	mkdir -p target/workbench target/debug
	# Tests may still be running either executable. Publish complete files by rename.
	stage=$$(mktemp -d target/workbench/.stage.XXXXXX)
	trap 'rm -rf "$$stage"' EXIT
	for exe in solverforge-workbench workbench-testkit; do
	  install -m 755 "target/workbench-build/release/$$exe" "$$stage/$$exe"
	  mv -f "$$stage/$$exe" "target/workbench/$$exe"
	done

# Let Cargo track the engine workspace, including local edits and deleted files.
.PHONY: workbench
workbench: banner $(WORKBENCH_EXE)
	@$(call step,Stage the pinned engine and test model)
	install -D -m 755 $(WORKBENCH_EXE) target/debug/solverforge-workbench

.PHONY: qmltest
qmltest:
	d=$$(mktemp -d)
	trap 'rm -rf "$$d"' EXIT
	m="$$d/ai/solverforge/studio"
	mkdir -p "$$m"
	printf '%s\n' 'module ai.solverforge.studio' 'singleton Theme 1.0 Theme.qml' > "$$m/qmldir"
	cp apps/studio/qml/Theme.qml "$$m/"
	mkdir -p "$$m/../assets/icons"
	cp apps/studio/assets/icons/*.svg "$$m/../assets/icons/"
	for component in ScoreLevel ScoreReadout EquationText InspectorSplit PageViewport ExperimentMatrix Octagon Caption Meta Digest Sigil StudioButton ChatMessage ToolActivity ActionMenu ActionItem ContextArea Keycap; do
	    cp "apps/studio/qml/$$component.qml" "$$m/"
	    printf '%s 1.0 %s.qml\n' "$$component" "$$component" >> "$$m/qmldir"
	done
	QT_QPA_PLATFORM=offscreen QT_QUICK_BACKEND=software "$(QMLTESTRUNNER)" -import "$$d" -input apps/studio/tests

test: banner $(HIGHS_LIB)/pkgconfig/highs.pc workbench qmltest
	@$(call step,Run workspace and seeded-fault tests)
	cargo test --locked --workspace
	cargo test --locked --manifest-path engine/Cargo.toml -p solverforge-workbench-host roads
	cargo test --locked --manifest-path engine/Cargo.toml -p solverforge-workbench-testkit --test contract
	cargo test --locked -p studio-validation --features seed-capacity-fault --test scenario_a
	cargo test --locked -p dispatch --features seed-capacity-fault --test benchmark
	# The seeded tests leave a fault-seeded worker in target/debug, which the
	# service refuses; put the real one back for the desktop.
	cargo build --locked -p studio-validation --bin studio-check

test-quick: banner
	@$(call step,Run project and agent unit tests)
	cargo test --locked -p studio-project -p studio-agent --lib

test-unit: banner $(HIGHS_LIB)/pkgconfig/highs.pc
	@$(call step,Run unit tests in every crate)
	cargo test --locked --workspace --lib --bins

test-one: banner $(HIGHS_LIB)/pkgconfig/highs.pc
	@$(call step,Run $(TEST))
	test -n "$(TEST)" || { echo 'Name a test: make test-one TEST=name' >&2; exit 2; }
	cargo test --locked --workspace "$(TEST)" -- --nocapture

# Lint the QML against the module the build generated: its qmldir and
# qmltypes, with the sources it names.
# Keep the desktop's embedded service digest aligned with its sibling binaries.
# Absolute paths: qmllint 6.12 does not match a relative file to its qmldir singleton.
qmllint: banner
	@$(call step,Lint QML against the generated Qt module)
	cargo build --locked -p studio -p studio-service -p studio-validation --bins
	qmldir=$$( { ls -t target/qml_modules/ai/solverforge/studio/qmldir 2>/dev/null || true; } ; find target/debug/build -name qmldir -path '*ai/solverforge/studio*' 2>/dev/null | while read -r f; do printf '%s %s\n' "$$(stat -c %Y "$$f")" "$$f"; done | sort -rn | cut -d' ' -f2- | awk 'NR == 1'); \
	if [ -z "$$qmldir" ]; then \
	  echo "qmldir not produced by the studio build (cxx-qt export missing)" >&2; \
	  find target/debug/build -maxdepth 1 -type d -name 'studio-*' >&2; \
	  exit 1; \
	fi; \
	rm -rf $(QML_STAGE) && mkdir -p $(QML_STAGE)/ai/solverforge/studio; \
	cp "$$qmldir" "$$(dirname "$$qmldir")/plugin.qmltypes" $(QML_STAGE)/ai/solverforge/studio/; \
	ln -s "$(CURDIR)/apps/studio/qml" $(QML_STAGE)/ai/solverforge/studio/qml; \
	ln -s "$(CURDIR)/apps/studio/style" $(QML_STAGE)/ai/solverforge/studio/style; \
	"$(QMLLINT)" --max-warnings 0 -I $(CURDIR)/$(QML_STAGE) $(CURDIR)/$(QML_STAGE)/ai/solverforge/studio/qml/*.qml \
	  $(CURDIR)/$(QML_STAGE)/ai/solverforge/studio/style/*.qml

$(CURDIR)/target/highs/lib/pkgconfig/highs.pc: ci/highs.sh | banner
	bash ci/highs.sh

case: banner $(HIGHS_LIB)/pkgconfig/highs.pc
	@$(call step,Compare the capacity probe with the expected result)
	RUSTFLAGS="-L native=$(HIGHS_LIB)" LD_LIBRARY_PATH="$(HIGHS_LIB)" \
	  cargo run --locked --release -q -p studio-capacity-check -- samples/van-loading/load.lp \
	  | diff - samples/van-loading/observed.txt
	@$(call step,The probe fails when the capacity is wrong)
	@tmp=$$(mktemp -d); trap 'rm -rf "$$tmp"' EXIT; \
	neg=$$tmp/load.lp; log=$$tmp/probe.log; \
	awk '/^ van2:/ {sub(/<= 2$$/, "<= 1")} {print}' samples/van-loading/load.lp > "$$neg"; \
	set +e; \
	RUSTFLAGS="-L native=$(HIGHS_LIB)" LD_LIBRARY_PATH="$(HIGHS_LIB)" \
	  cargo run --locked --release -q -p studio-capacity-check -- "$$neg" > "$$log" 2>&1; \
	status=$$?; set -e; \
	test $$status -eq 101 || { cat "$$log"; echo "the probe exited $$status on a wrong capacity" >&2; exit 1; }; \
	grep -F 'Some(([2, 2], 15))' "$$log" || { cat "$$log"; exit 1; }

# `check` already runs the non-ignored service tests via cargo test --workspace.
# Standalone acceptance also needs those tests; pre-release adds only the rest.
.PHONY: acceptance-service acceptance-extra acceptance-gateway
acceptance-gateway:
	bash ci/acceptance-gateway.sh

acceptance: acceptance-service acceptance-extra

acceptance-service: case workbench
	cargo test --locked -p studio-service --test ipc --test workbench
	cargo test --locked -p studio-service --test custom --test commands -- --test-threads 1

acceptance-extra: case workbench pi-runtime
	cargo build --locked -p studio-service --bin studio-service
	cargo run --locked -p studio-agent --example pi_contract -- target/debug/pi/pi
	bash ci/scenario-a.sh
	@$(call step,Exercise sandboxed Hermes and generated models)
	cargo test --locked -p studio-agent --test live_gateway --test manual_approval -- --ignored --test-threads 1
	cargo test --locked -p studio-service --test workbench --test investigation -- --ignored --test-threads 1
	# Share Cargo artifacts, not service data. Print failures before the suite ends.
	cargo test --locked -p studio-service --test custom -- --ignored --test-threads 1 --nocapture
	STUDIO_CUSTOM_TARGET="$(CURDIR)/target/custom-models" cargo test --locked -p studio-service --test commands -- --ignored --test-threads 1 --nocapture

.PHONY: web-instruments
web-instruments: banner
	@$(call step,Build the Qt WebAssembly UI and volume test)
	bash ci/web-instruments.sh

.PHONY: web-image
web-image: web-instruments $(HIGHS_LIB)/pkgconfig/highs.pc $(WORKBENCH_EXE)
	@$(call step,Package and check the local browser workspace)
	bash ci/web-image.sh

.PHONY: web-run
web-run:
	bash packaging/web-run.sh

# Windows build from Linux (exercised under Wine). Needs:
#   rustup target add x86_64-pc-windows-gnullvm
#   Qt 6.9.1 win64_llvm_mingw under ~/tools/qt-windows (aqtinstall)
#   llvm-mingw under ~/tools/llvm-mingw (must be on PATH)
#   QMAKE pointing at the wrapper that applies the cross qt.conf
WINE ?= wine
WIN_QT ?= $(HOME)/tools/qt-windows/6.9.1/llvm-mingw_64
WIN_TOOLS ?= $(HOME)/tools/llvm-mingw/llvm-mingw-20231128-ucrt-ubuntu-20.04-x86_64/bin

windows: banner target/win-qmake
	@$(call step,Cross-build for Windows with LLVM-MinGW)
	PATH="$(WIN_TOOLS):$(PATH)" QMAKE="$(CURDIR)/target/win-qmake" \
	  cargo build --locked --target x86_64-pc-windows-gnullvm -p studio -p studio-service
	cp $(WIN_QT)/bin/libc++.dll $(WIN_QT)/bin/libunwind.dll \
	  target/x86_64-pc-windows-gnullvm/debug/
	PATH="$(WIN_TOOLS):$(PATH)" bash packaging/modeling.sh target/x86_64-pc-windows-gnullvm/debug x86_64-pc-windows-gnullvm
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
	@$(call step,Run Windows IPC tests under Wine)
	cp $(WIN_QT)/bin/libunwind.dll target/x86_64-pc-windows-gnullvm/debug/deps/
	PATH="$(WIN_TOOLS):$(PATH)" QMAKE="$(CURDIR)/target/win-qmake" \
	  CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_RUNNER="$(WINE)" \
	  cargo test --locked --target x86_64-pc-windows-gnullvm -p studio-service --test ipc

.PHONY: msi
msi: banner
	@$(call step,Create the Windows installer and ZIP)
	bash packaging/windows/msi.sh "$(WIN_STAGE)"

# The service spawns studio-check (HiGHS loads beside it via $$ORIGIN)
# and the engine from its own directory.
stage: banner $(HIGHS_LIB)/pkgconfig/highs.pc $(WORKBENCH_EXE)
	@$(call step,Build the runnable Linux application)
	# Regenerate the Qt metaobject and compiled QML together after bridge changes.
	cargo clean --release -p studio
	cargo build --locked --release -p studio -p studio-service
	cargo build --locked --release -p studio-validation --bin studio-check
	rm -rf dist/$(BUNDLE) && mkdir -p dist/$(BUNDLE)/bin dist/$(BUNDLE)/licenses/fonts
	install -m 0755 target/release/studio target/release/studio-service target/release/studio-check $(WORKBENCH_EXE) dist/$(BUNDLE)/bin/
	cp -P $(HIGHS_LIB)/libhighs.so* dist/$(BUNDLE)/bin/
	bash packaging/pi.sh dist/$(BUNDLE)/bin
	bash packaging/modeling.sh dist/$(BUNDLE)/bin
	bash packaging/linux-qt.sh dist/$(BUNDLE)
	bash packaging/model-host.sh dist/$(BUNDLE)/share/solverforge-studio/workbench
	bash packaging/sample.sh dist/$(BUNDLE)/bin/samples
	install -m 0755 packaging/install-linux.sh dist/$(BUNDLE)/install.sh
	install -m 0644 apps/studio/assets/brand/icon-256.png dist/$(BUNDLE)/share/ai.solverforge.studio.png
	install -m 0644 apps/studio/fonts/licenses/*.txt dist/$(BUNDLE)/licenses/fonts/
	install -m 0644 LICENSE NOTICE dist/$(BUNDLE)/licenses/
	bash ci/licenses.sh target/licenses.tsv
	install -m 0644 target/licenses.tsv dist/$(BUNDLE)/licenses/dependencies.tsv
	(cd dist/$(BUNDLE) && find bin share licenses install.sh -type f -print0 | LC_ALL=C sort -z | xargs -0 sha256sum > SHA256SUMS)
	# Qt is a runtime prerequisite. Keep its SDK visible without exposing build-tree HiGHS.
	qt_libs=$$("$${QMAKE:-qmake6}" -query QT_INSTALL_LIBS)
	env -u STUDIO_WORKBENCH_ENGINE LD_LIBRARY_PATH="$$qt_libs" bash ci/launch.sh "$(CURDIR)/dist/$(BUNDLE)/bin/studio"
	@echo "dist/$(BUNDLE)/bin/studio"

package: stage
	@$(call step,Build the Linux archive and checksum)
	cd dist && tar --owner=0 --group=0 --sort=name -czf $(BUNDLE).tar.gz $(BUNDLE) \
	  && sha256sum $(BUNDLE).tar.gz > $(BUNDLE).tar.gz.sha256
	@echo "dist/$(BUNDLE).tar.gz"

# The staged bundle's own installer: verified copy, atomic switch, menu entry.
install: stage
	@$(call step,Install Studio for this user)
	dist/$(BUNDLE)/install.sh install

rollback: banner
	@$(call step,Switch back to the previous build)
	"$$HOME/.local/opt/solverforge-studio/current/install.sh" rollback

version:
	@printf '%s\n' '$(VERSION)'

# Preview only: csemver writes nothing with --dry-run.
bump-dry: banner
	@$(call step,Preview the next release)
	csemver --dry-run

pre-release: check acceptance-extra package bump-dry
	@$(palette)
	printf '%s$(CHECK)  Local checks passed for Studio %s%s\n' "$$mint" '$(VERSION)' "$$reset"

release:
	@bash ci/release.sh

clean: banner
	@$(call step,Remove build output and dist/)
	cargo clean
	rm -rf dist
