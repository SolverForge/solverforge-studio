#!/usr/bin/env bash
# Check a running local instrument host against the exact staged WASM file.
set -euo pipefail
origin=${1:-http://127.0.0.1:8087}
site=${2:-${CARGO_TARGET_DIR:-target}/web/site}
entry=$(curl -fsS --retry 5 --retry-all-errors -o /dev/null -w '%{redirect_url}' "$origin/")
[[ $entry == "$origin/ui/"* && ${entry#"$origin/ui/"} =~ ^[0-9a-f]{64}/$ ]]
headers=$(curl -fsSI "$entry" | tr -d '\r')
grep -ixq 'cache-control: no-store' <<<"$headers"
wasm=${entry}instruments.wasm
headers=$(curl -fsSI --compressed "$wasm" | tr -d '\r')
grep -ixq 'content-type: application/wasm' <<<"$headers"
grep -ixq 'content-encoding: gzip' <<<"$headers"
grep -ixq 'vary: Accept-Encoding' <<<"$headers"
grep -iq '^cache-control: .*immutable' <<<"$headers"
curl -fsS --compressed "$wasm" | cmp - "$site/instruments.wasm"
curl -fsS -H 'Accept-Encoding: identity' "$wasm" | cmp - "$site/instruments.wasm"
[[ $(curl -sS -o /dev/null -w '%{redirect_url}' "$origin/ui/old/") == "$entry" ]]
for url in "$origin/ui/old/instruments.wasm" "${entry}CMakeCache.txt" "${entry}instruments.wasm.gz" "$origin/service.shutdown"; do
    [[ $(curl -sS -o /dev/null -w '%{http_code}' "$url") == 404 ]]
done
printf 'PASS: %s matches the staged module with gzip and identity; stale and unlisted assets refused\n' "$entry"
