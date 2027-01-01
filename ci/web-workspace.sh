#!/usr/bin/env bash
# Disposable, local-only workspace. Keep the owner token out of argv and logs.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
image=${1:-localhost/studio-web:local}
fixture=$(realpath "${CARGO_TARGET_DIR:-target}/release/examples/pi_contract")
test -x "$fixture"
tmp=$(mktemp -d)
trap 'if [[ -n ${id:-} ]]; then "$runtime" stop -t 5 "$id" >/dev/null; fi; rm -rf "$tmp"' EXIT
umask 077
openssl rand -hex -out "$tmp/owner" 32
# Parent directory stays private; the rootless container maps uid 1000.
chmod 444 "$tmp/owner"
printf 'user = "studio:%s"\n' "$(<"$tmp/owner")" > "$tmp/auth"
# Docker defaults tmpfs to noexec. Cargo runs build scripts under /data/state.
data_exec=noexec
if [[ ${STUDIO_WEB_CUSTOM:-0} == 1 ]]; then data_exec=exec; fi
id=$("$runtime" run -d --rm --pids-limit=64 --read-only --tmpfs /tmp:rw,nosuid,nodev,size=256m \
    --tmpfs "/data:rw,$data_exec,nosuid,nodev,mode=1777,size=${STUDIO_WEB_DATA_SIZE:-512m}" \
    --cap-drop=ALL --security-opt=no-new-privileges \
    -v "$fixture:/pi-contract:ro" \
    -v "$tmp/owner:/run/secrets/studio-owner:ro" -p 127.0.0.1::8080 \
    "$image")
url=http://127.0.0.1:8087
# Exercise the public origin without contending with a running workspace.
address=$("$runtime" port "$id" 8080/tcp)
[[ $address == 127.0.0.1:* ]]
http=(curl --connect-to "127.0.0.1:8087:$address")
status=$("${http[@]}" --retry 5 --retry-all-errors -sS -o /dev/null -w '%{http_code}' "$url/") || { "$runtime" logs "$id"; exit 1; }
[[ $status == 401 ]]
request=("${http[@]}" -fsS --config "$tmp/auth" "$url/api/ui")
[[ $("${http[@]}" -s --config "$tmp/auth" -o /dev/null -w '%{http_code}' -H 'Origin: https://untrusted.invalid' --json '{}' "$url/api/ui") == 403 ]]
call() {
    local args='{}'
    if [[ $# -ge 2 ]]; then args=$2; fi
    jq -nc --argjson args "$args" --arg id "req-$(openssl rand -hex 16)" --arg op "$1" '{id:$id,op:$op,args:$args}' | "${request[@]}" -H "Origin: $url" --json @-
}
call service.shutdown | jq -e '.ok == false' >/dev/null
opened=$(call project.sample)
project=$(jq -er '.project.id' <<<"$opened")
revision=$(jq -er '.revision.id' <<<"$opened")
check() {
    jq -nc --arg project "$project" --arg revision "$revision" --arg op "check.$1" \
        --argjson args "$2" --arg id "${3:-req-$(openssl rand -hex 16)}" \
        '{id:$id,op:$op,project:$project,revision:$revision,args:$args}' | "${request[@]}" -H "Origin: $url" --json @-
}
initial=$(check inspect '{}')
move=$(jq -ce '{parent:.active,item:"C-101",destination:"van-2",pins:["C-100"]}' <<<"$initial")
preview() {
    check preview "$move" | jq -ce '.proposal | select(.diff.plan.objective == 6 and
        (.diff.plan.report.capacity_check.resources | any(.id=="van-3" and .load==100))) | {preview,digest}'
}
parent=$(jq -er '.active' <<<"$initial")
check discard "$(preview)" | jq -e --arg p "$parent" '.active==$p' >/dev/null
receipt=req-$(openssl rand -hex 16)
regression=$(check capture '{}' "$receipt" | jq -er .regression)
child=$(check apply "$(preview)" | jq -er .active)
[[ $child != "$parent" ]]
check capture '{}' "$receipt" | jq -e --arg c "$child" --arg r "$regression" '.regression==$r and .active==$c' >/dev/null
check correct_sample "$(jq -nc --arg r "$regression" '{regression:$r}')" | jq -e \
    --arg digest "$(jq -er .dossier.digest <<<"$initial")" '.dossier.digest==$digest and
    .comparison.before.replay.hard==0 and .comparison.after.replay.hard<0 and
    .comparison.before.free.check.valid==false and .comparison.after.free.check.valid==true' >/dev/null
echo 'Workspace: discarded, saved, applied, retried and replayed the same sample regression'
call project.list | jq -e '.ok and (.projects | length == 1)' >/dev/null
call workbench.models | jq -e '.ok and (.models | length > 0)' >/dev/null
echo 'Workspace: owner, origin, operation filter, sample and catalog passed'
call project.upload '{"files":[{"name":"../outside","data":"YQ=="}]}' | jq -e '.ok == false' >/dev/null
upload=$(jq -nc --rawfile lp docs/studio/case/crew.lp '{files:[{name:"crew.lp",data:($lp|@base64)}]}')
copy=$(call project.upload "$upload")
jq -e '.ok and .project.id and .revision.id' <<<"$copy" >/dev/null
call project.download "$(jq -c '{path:.project.path}' <<<"$copy")" | jq -er .download | base64 -d | tar -xOf - project/crew.lp | cmp - docs/studio/case/crew.lp
call workbench.export_dispatch | jq -er .download | base64 -d | tar -tf - > "$tmp/kit-list"
grep -Fxq 'dispatch-kit/MODEL.md' "$tmp/kit-list"
echo 'Workspace: uploaded LP and downloaded source archive'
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
call workbench.export "$(jq -nc --arg run "$run" '{run:$run}')" | jq -er .download | base64 -d | jq -e 'type == "object"' >/dev/null
echo 'Workspace: created a dataset and completed a native solve'
# Optional qualification: compile a real generated project in this image.
if [[ ${STUDIO_WEB_CUSTOM:-0} == 1 ]]; then
    src=crates/service/tests/fixtures/custom/crew-tasks
    git -C "$src" ls-files -z -- Cargo.toml Cargo.lock README.md solver.toml solverforge.app.toml src |
        while IFS= read -r -d '' name; do
            jq -nc --arg name "$name" --rawfile source "$src/$name" '{name:$name,data:($source|@base64)}'
        done | jq -sc --arg id "req-$(openssl rand -hex 16)" '{id:$id,op:"workbench.model_upload",args:{files:.}}' |
        "${request[@]}" -H "Origin: $url" --json @- > "$tmp/upload"
    path=$(jq -er .path "$tmp/upload")
    model=$(jq -nc --arg path "$path" '{path:$path,model:"crew-tasks"}')
    review=$(call workbench.model_preview "$model")
    jq -e '.ok and .review.version' <<<"$review" >/dev/null || { jq '{error,code}' <<<"$review"; exit 1; }
    started=$(call workbench.model_register "$(jq -c --argjson m "$model" '$m + {review:.review}' <<<"$review")")
    build=$(jq -ec '{build:.build.id} | select(.build)' <<<"$started") || { jq '{error,code}' <<<"$started"; exit 1; }
    for _ in {1..900}; do
        progress=$(call workbench.model_build "$build")
        case $(jq -r '.build.status' <<<"$progress") in
            done) break ;;
            queued|building) sleep 2 ;;
            *) jq '{error,build:(.build|{status,error,log:.log[-1400:]})}' <<<"$progress"; exit 1 ;;
        esac
    done
    jq -e '.build.status == "done" and .build.build_identity' <<<"$progress" >/dev/null
    source=$(call workbench.variant_source '{"model":"crew-tasks"}')
    edit=$(jq -ec 'select(.ok) | "src/constraints/spread_hours.rs" as $f | {model:"crew-tasks",revision,edits:{($f):(.sources[$f]+"\n")}}' <<<"$source")
    variant=$(call workbench.variant_review "$edit" | jq -er .variant)
    draft=$(call workbench.variant_draft_save "$edit" | jq -er .id)
    call workbench.variant_create "$(jq -c --arg id "$draft" '.+{id:$id,path:"alternate"}' <<<"$edit")" |
        jq -e --arg v "$variant" '.ok and .record.variant == $v and .record.accepted_by == "ui"' >/dev/null
    call workbench.model '{"model":"crew-tasks"}' | jq -e .ok >/dev/null
    echo 'Workspace: compiled a custom model, inspected it and accepted a reviewed source variant'
fi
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
