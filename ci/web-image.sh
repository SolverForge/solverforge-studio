#!/usr/bin/env bash
# Package the browser workspace without sending either SDK to the runtime.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
out=$(realpath "${CARGO_TARGET_DIR:-target}")
site=$out/web/site
test -s "$site/instruments.wasm.gz" || { echo 'Run make web-instruments first' >&2; exit 1; }
cargo build --locked --release -p studio-web -p studio-service --features studio-service/container-worker
cargo build --locked --release -p studio-agent --example pi_contract
cargo build --locked --release -p studio-validation --bin studio-check
stage=$(mktemp -d "$out/web/image.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
mkdir "$stage/site"
bash packaging/pi.sh "$stage"
bash packaging/modeling.sh "$stage"
bash packaging/sample.sh "$stage/samples"
mkdir "$stage/bin"
bash packaging/model-host.sh "$stage/bin/workbench"
bash packaging/web-replay.sh "$out" "$stage/bin/replay"
install -m 755 "$out/release/"{studio-web,studio-service,studio-check} \
    target/workbench/solverforge-workbench "$stage/bin/"
cp -P "${HIGHS_LIB_DIR:-target/highs/lib}"/libhighs.so* "$stage/bin/"
install -m 644 apps/web/Dockerfile "$stage/"
for name in index.html instruments.js instruments.wasm qtloader.js qtlogo.svg favicon.ico; do
    gzip -dc "$site/$name.gz" | cmp - "$site/$name"
    install -m 644 "$site/$name" "$site/$name.gz" "$stage/site/"
done
image=$("$runtime" build --quiet --network=none "$stage")
"$runtime" run --rm --network=none --read-only --tmpfs /tmp:rw,nosuid,nodev,size=128m \
    --cap-drop=ALL --security-opt=no-new-privileges "$image" --check-pi
bash ci/web-runtime.sh "$image"
bash ci/web-workspace.sh "$image"
"$runtime" tag "$image" localhost/studio-web:local
if [[ ${STUDIO_WEB_PACKAGE:-0} == 1 ]]; then
    bash ci/release/web.sh "$image"
fi
