#!/usr/bin/env bash
# Exercise the exact local CLI that Pi uses, with no gateway or outside network.
set -euo pipefail
runtime=${CONTAINER_RUNTIME:-docker}
image=${1:-localhost/studio-web:local}
id=$("$runtime" run -d --rm --network=none --read-only --tmpfs /tmp:rw,nosuid,nodev,size=256m \
    --cap-drop=ALL --security-opt=no-new-privileges "$image" /srv --container)
trap '"$runtime" stop -t 5 "$id" >/dev/null' EXIT
call() {
    "$runtime" exec -i "$id" studio-service --data-dir /tmp/data call "$1" <<<"$2"
}
call models '{}' | jq -e '.ok and (.models | length > 0)' >/dev/null
"$runtime" exec "$id" cp -R /usr/local/bin/samples/van-loading /tmp/van-loading
opened=$(call project_open_folder '{"path":"/tmp/van-loading","request_id":"sample-open"}')
project=$(jq -er '.project.id' <<<"$opened")
check=$(call check_inspect "$(jq -nc --arg project "$project" '{project:$project}')")
jq -e '.ok and .sample and .dossier.highs == "1.12.0" and
    .dossier.parent.report.domain_feasibility == "fail" and
    (.dossier.parent.report.capacity_check.resources | any(.id == "van-3" and .load == 101 and .capacity == 100))' \
    <<<"$check" >/dev/null
move=$(jq -c --arg project "$project" '{project:$project,revision,parent:.active,item:"C-101",
    destination:"van-2",pins:["C-100"],request_id:"sample-preview"}' <<<"$check")
preview=$(call check_preview "$move")
jq -e '.ok and .diff.plan.objective == 6 and .diff.plan.report.domain_feasibility == "pass"' \
    <<<"$preview" >/dev/null
printf '%s\n' 'PASS: model catalog loaded, Van 3 failed at 101/100, C-101 repair passed at six minutes'
