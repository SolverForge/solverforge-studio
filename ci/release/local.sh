#!/usr/bin/env bash
set -euo pipefail
cd "${1:?candidate directory}"
sha=${2:?commit}
clean() {
    test "$(git rev-parse HEAD)" = "$sha"
    test -z "$(git status --porcelain)"
}
clean
mkdir -p evidence/release
log=evidence/release/$sha.log
# Never let a previous successful run mask a failed requalification.
rm -f "$log.ok"
unset MAKEFLAGS MFLAGS MAKELEVEL HIGHS_LIB_DIR
xvfb-run -a -s '-screen 0 1280x900x24' make pre-release 2>&1 | tee "$log"
clean
sha256sum "$log" > "$log.ok"
