# SolverForge Studio entry points (PLAN §9, repository discipline).
#   make check       formatting, Clippy, tests, QML lint, the supplied capacity case
#   make acceptance  real flows: the capacity case and the live Hermes gateway
#   make package     the Linux bundle with checksums in dist/

SHELL := /bin/bash
.SHELLFLAGS := -euo pipefail -c

HIGHS_LIB ?= /srv/lab/dev/solverforge/solverforge-bench/build/ortools/or-tools_x86_64_openSUSE-15.6_cpp_v9.15.6755/lib64
QMLLINT ?= qmllint6
QML_STAGE := target/qmllint
VERSION := $(shell cargo metadata --locked --format-version 1 --no-deps | jq -r '.packages[] | select(.name == "studio") | .version')
BUNDLE := solverforge-studio-$(VERSION)-linux-$(shell uname -m)

.PHONY: check fmt clippy test qmllint case acceptance package

check: fmt clippy test qmllint case

fmt:
	cargo fmt --all -- --check

clippy:
	cargo clippy --locked --workspace --all-targets -- -D warnings

test:
	cargo test --locked --workspace

# Lint the QML against the module the build generated: its qmldir and
# qmltypes, with the sources it names.
qmllint:
	cargo build --locked -p studio
	qmldir=$$(ls -t target/debug/build/studio-*/out/qt-build-utils/qml_modules/ai/solverforge/studio/qmldir | head -1); \
	rm -rf $(QML_STAGE) && mkdir -p $(QML_STAGE)/ai/solverforge/studio; \
	cp "$$qmldir" "$$(dirname "$$qmldir")/plugin.qmltypes" $(QML_STAGE)/ai/solverforge/studio/; \
	ln -s "$(CURDIR)/apps/studio/qml" $(QML_STAGE)/ai/solverforge/studio/qml; \
	$(QMLLINT) --max-warnings 0 -I $(QML_STAGE) apps/studio/qml/*.qml

case:
	RUSTFLAGS="-L native=$(HIGHS_LIB)" LD_LIBRARY_PATH="$(HIGHS_LIB)" \
	  cargo run --locked --release -q -p studio-capacity-check -- docs/studio/case/load.lp \
	  | diff - docs/studio/case/observed.txt

acceptance: case
	cargo test --locked -p studio-agent --test live_gateway -- --ignored --test-threads 1

package:
	cargo build --locked --release -p studio -p studio-service
	rm -rf dist/$(BUNDLE) && mkdir -p dist/$(BUNDLE)/bin dist/$(BUNDLE)/licenses/fonts
	install -m 0755 target/release/studio target/release/studio-service dist/$(BUNDLE)/bin/
	install -m 0644 apps/studio/fonts/licenses/*.txt dist/$(BUNDLE)/licenses/fonts/
	cd dist && tar --owner=0 --group=0 --sort=name -czf $(BUNDLE).tar.gz $(BUNDLE) \
	  && sha256sum $(BUNDLE).tar.gz > $(BUNDLE).tar.gz.sha256
	@echo "dist/$(BUNDLE).tar.gz"
