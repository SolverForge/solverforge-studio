#!/usr/bin/env bash
# Disposable, local-only workspace. Keep the owner token out of argv and logs.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
image=${1:-localhost/studio-web:instruments}
fixture=$(realpath "${CARGO_TARGET_DIR:-target}/release/examples/pi_contract")
test -x "$fixture"
tmp=$(mktemp -d)
trap 'if [[ -n ${id:-} ]]; then "$runtime" stop -t 5 "$id" >/dev/null; fi; rm -rf "$tmp"' EXIT
umask 077
openssl rand -hex -out "$tmp/owner" 32
# Parent directory stays private; the rootless container maps uid 1000.
chmod 444 "$tmp/owner"
printf 'user = "studio:%s"\n' "$(<"$tmp/owner")" > "$tmp/auth"
id=$("$runtime" run -d --rm --pids-limit=64 --read-only --tmpfs /tmp:rw,nosuid,nodev,size=256m \
    --tmpfs /data:rw,nosuid,nodev,mode=1777,size=512m \
    --cap-drop=ALL --security-opt=no-new-privileges \
    -v "$fixture:/pi-contract:ro" \
    -v "$tmp/owner:/run/secrets/studio-owner:ro" -p 127.0.0.1:8087:8080 \
    "$image" /srv --container --workspace)
url=http://127.0.0.1:8087
status=$(curl --retry 5 --retry-all-errors -sS -o /dev/null -w '%{http_code}' "$url/") || { "$runtime" logs "$id"; exit 1; }
[[ $status == 401 ]]
request=(curl -fsS --config "$tmp/auth" "$url/api/ui")
[[ $(curl -s --config "$tmp/auth" -o /dev/null -w '%{http_code}' -H 'Origin: https://untrusted.invalid' --json '{}' "$url/api/ui") == 403 ]]
call() {
    local args='{}'
    if [[ $# -ge 2 ]]; then args=$2; fi
    jq -nc --argjson args "$args" --arg id "req-$(openssl rand -hex 16)" --arg op "$1" '{id:$id,op:$op,args:$args}' | "${request[@]}" -H "Origin: $url" --json @-
}
call service.shutdown | jq -e '.ok == false' >/dev/null
call project.sample | jq -e '.ok and .project.id and .revision.id' >/dev/null
call project.list | jq -e '.ok and (.projects | length == 1)' >/dev/null
call workbench.models | jq -e '.ok and (.models | length > 0)' >/dev/null
echo 'Workspace: owner, origin, operation filter, sample and catalog passed'
created=$(call workbench.dataset_create '{"model":"employee-scheduling","demo":"","name":"Browser shift plan"}')
dataset=$(jq -er '.dataset.id' <<<"$created") || { jq '{error,code}' <<<"$created"; exit 1; }
queued=$(call workbench.solve "$(jq -nc --arg dataset "$dataset" '{dataset:$dataset,overrides:{solve:{seconds:1}}}')")
run=$(jq -er '.run.id' <<<"$queued") || { jq '{error,code}' <<<"$queued"; exit 1; }
for _ in {1..120}; do
    result=$(call workbench.run "$(jq -nc --arg run "$run" '{run:$run}')")
    case $(jq -r '.run.status' <<<"$result") in
        completed) if jq -e ' .run.check_pending != true' <<<"$result" >/dev/null; then break; fi; sleep .25 ;;
        queued|solving) sleep .25 ;;
        *) jq '{error,code,run:(.run|{status,error,message})}' <<<"$result"; exit 1 ;;
    esac
done
jq -e '.ok and .run.status == "completed" and .run.check_pending != true and .run.score != null and .run.judged_score == .run.score and .run.judged_feasible == .run.feasible' <<<"$result" >/dev/null
echo 'Workspace: created a dataset and completed a native solve'
"$runtime" exec -d "$id" /pi-contract --serve-fixture >/dev/null
for _ in {1..50}; do
    if "$runtime" exec "$id" test -s /data/pi/models.json; then break; fi
    sleep .1
done
attached=$(call pi.attach '{"fresh":true,"binding":""}')
session=$(jq -er '.session' <<<"$attached")
jq -e '.models | any(.provider == "fixture" and .id == "local")' <<<"$attached" >/dev/null
call pi.model "$(jq -nc --arg session "$session" '{session:$session,provider:"fixture",model:"local"}')" | jq -e .ok >/dev/null
call pi.prompt "$(jq -nc --arg session "$session" '{session:$session,message:"independent"}')" | jq -e .ok >/dev/null
cursor=0
for _ in {1..16}; do
    events=$(call pi.events "$(jq -nc --arg session "$session" --argjson cursor "$cursor" '{session:$session,cursor:$cursor}')")
    cursor=$(jq -er '.cursor' <<<"$events")
    if jq -e '.events | any(.type == "agent_end")' <<<"$events" >/dev/null; then break; fi
done
jq -e '.events | any(.type == "agent_end")' <<<"$events" >/dev/null
call pi.attach "$(jq -nc --arg binding "$session" '{binding:$binding}')" | jq -e '.ok and (.messages | any(.role == "assistant" and (.content | tostring | contains("finished"))))' >/dev/null
echo 'Workspace: Pi turn, streamed events and same-session history passed (loopback fixture)'
