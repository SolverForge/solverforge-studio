#!/usr/bin/env bash
# Package the local browser test without sending either SDK to the runtime.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
out=$(realpath "${CARGO_TARGET_DIR:-target}")
site=$out/web/site
test -s "$site/instruments.wasm.gz" || { echo 'Run make web-instruments first' >&2; exit 1; }
cargo build --locked --release -p studio-web
stage=$(mktemp -d "$out/web/image.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/site"
bash packaging/pi.sh "$stage"
bash packaging/modeling.sh "$stage"
install -m 755 "$out/release/studio-web" "$stage/"
install -m 644 apps/web/Dockerfile "$stage/"
for name in index.html instruments.js instruments.wasm qtloader.js qtlogo.svg favicon.ico; do
    gzip -dc "$site/$name.gz" | cmp - "$site/$name"
    install -m 644 "$site/$name" "$site/$name.gz" "$stage/site/"
done
image=$("$runtime" build --quiet --network=none "$stage")
"$runtime" run --rm --network=none --read-only --tmpfs /tmp:rw,nosuid,nodev,size=128m \
    --cap-drop=ALL --security-opt=no-new-privileges "$image" --check-pi
"$runtime" tag "$image" localhost/studio-web:instruments
