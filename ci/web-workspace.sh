#!/usr/bin/env bash
# Disposable, local-only workspace. Keep the owner token out of argv and logs.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
image=${1:-localhost/studio-web:instruments}
tmp=$(mktemp -d)
trap 'if [[ -n ${id:-} ]]; then "$runtime" stop -t 5 "$id" >/dev/null; fi; rm -rf "$tmp"' EXIT
umask 077
openssl rand -hex -out "$tmp/owner" 32
# Parent directory stays private; the rootless container maps uid 1000.
chmod 444 "$tmp/owner"
printf 'user = "studio:%s"\n' "$(<"$tmp/owner")" > "$tmp/auth"
id=$("$runtime" run -d --rm --read-only --tmpfs /tmp:rw,nosuid,nodev,size=256m \
    --tmpfs /data:rw,nosuid,nodev,mode=1777,size=512m \
    --cap-drop=ALL --security-opt=no-new-privileges \
    -v "$tmp/owner:/run/secrets/studio-owner:ro" -p 127.0.0.1:8087:8080 \
    "$image" /srv --container --workspace)
url=http://127.0.0.1:8087
status=$(curl --retry 5 --retry-all-errors -sS -o /dev/null -w '%{http_code}' "$url/") || { "$runtime" logs "$id"; exit 1; }
[[ $status == 401 ]]
request=(curl -fsS --config "$tmp/auth" "$url/api/ui")
[[ $(curl -s --config "$tmp/auth" -o /dev/null -w '%{http_code}' -H 'Origin: https://untrusted.invalid' --json '{}' "$url/api/ui") == 403 ]]
call() {
    jq -nc --arg id "req-$(openssl rand -hex 16)" --arg op "$1" '{id:$id,op:$op,args:{}}' | "${request[@]}" -H "Origin: $url" --json @-
}
call service.shutdown | jq -e '.ok == false' >/dev/null
call project.sample | jq -e '.ok and .project.id and .revision.id' >/dev/null
call project.list | jq -e '.ok and (.projects | length == 1)' >/dev/null
call workbench.models | jq -e '.ok and (.models | length > 0)' >/dev/null
echo 'Workspace: owner, origin, operation filter, sample and catalog passed'
