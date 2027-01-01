#!/usr/bin/env bash
# Build both sides from the actual source handoff. No Cargo or downloads on replay.
set -euo pipefail
out=$1
dest=$2
mkdir -p target
work=$(mktemp -d target/replay.XXXXXXXX)
trap 'rm -rf "$work"' EXIT
"$out/release/studio-web" --export-sample "$work/kit"
mkdir -p "$dest"
cp "$work/kit/SHA256SUMS" "$dest/"
build() {
    cargo build --locked --release --manifest-path "$work/kit/Cargo.toml" --workspace \
        --target-dir "$out/web/replay" --bin dispatch-service --bin dispatch-check "$@"
}
build --features dispatch/seed-capacity-fault
install -m 755 "$out/web/replay/release/dispatch-service" "$dest/seeded"
install -m 755 "$out/web/replay/release/dispatch-check" "$dest/dispatch-check"
build
cmp "$out/web/replay/release/dispatch-check" "$dest/dispatch-check"
install -m 755 "$out/web/replay/release/dispatch-service" "$dest/corrected"
