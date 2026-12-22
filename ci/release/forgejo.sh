#!/usr/bin/env bash
# Use the operator's short-lived credential helpers, never a stored CI token.
set -euo pipefail
scripts=${FORGEJO_SCRIPTS:?set FORGEJO_SCRIPTS to the operator helper directory}
repo=SolverForge/solverforge-studio
if [[ $1 == push ]]; then
    exec "$scripts/push-branch.sh" --remote git.local --branch "${2:?ref}"
fi
# shellcheck source=/dev/null
source "$scripts/forgejo-common.sh"
forgejo_preflight
name=studio-qualification-$$-$(date +%s)
trap 'forgejo_remove_token "$name"' EXIT
token=$(forgejo_issue_token "$name" read:repository)
fj() {
    curl --retry 3 --max-time 45 -fsS -H "Authorization: token $token" \
        "$FORGEJO_BASE_URL/api/v1/repos/$repo/$1"
}
case $1 in
    master) fj branches/master | jq -er .commit.id; exit ;;
    tag) fj "tags/${2:?tag}" | jq -er .commit.sha; exit ;;
esac
sha=${2:?commit}
driver=${3:?workflow commit}
runs() {
    local count page
    count=$(fj 'actions/runs?limit=1' | jq -er .total_count)
    for ((page=1; page<=(count+49)/50; ++page)); do
        fj "actions/runs?limit=50&page=$page" | jq -c --arg sha "$driver" '
            .workflow_runs[] | select(.commit_sha==$sha and .prettyref=="master") |
            {id,event:(.trigger_event // .event),workflow_id,status, candidate:(try (.event_payload|fromjson|.inputs.candidate) catch null)}'
    done
}
if [[ $1 == development ]]; then
    for _ in {1..120}; do
        statuses=$(runs | jq -sc '[.[]|select(.event=="push" and (.workflow_id=="ci.yml" or .workflow_id=="windows.yml"))] | group_by(.workflow_id) | map(max_by(.id).status)')
        echo "Forgejo development: $statuses"
        case $statuses in
            *failure*|*cancel*) exit 1 ;;
            '["success","success"]') exit 0 ;;
        esac
        sleep 30
    done
    exit 124
fi
[[ $1 == qualify ]]
receipt=${4:?receipt directory}/forgejo
if [[ ! -s $receipt ]]; then
    test "$(fj branches/master | jq -er .commit.id)" = "$driver"
    "$scripts/dispatch-workflow.sh" --owner SolverForge --repo solverforge-studio \
        --workflow distribution.yml --ref master --input "candidate=$sha"
    for _ in {1..12}; do
        id=$(runs | jq -sr --arg sha "$sha" '[.[] | select(.event=="workflow_dispatch" and .workflow_id=="distribution.yml" and .candidate==$sha)] | max_by(.id).id // empty')
        if [[ $id =~ ^[0-9]+$ ]]; then echo "$id" > "$receipt"; break; fi
        sleep 5
    done
fi
[[ -s $receipt ]] || { echo "No matching Forgejo distribution run for $sha" >&2; exit 1; }
id=$(<"$receipt")
for _ in {1..360}; do
    status=$(fj "actions/runs/$id" | jq -er --arg driver "$driver" --arg sha "$sha" '
        select(.commit_sha==$driver and .prettyref=="master" and (.trigger_event // .event)=="workflow_dispatch" and .workflow_id=="distribution.yml") |
        select((try (.event_payload|fromjson|.inputs.candidate) catch null)==$sha) | .status')
    echo "Forgejo qualification $id: $status"
    case $status in
        success) exit 0 ;;
        waiting|running|pending|queued|blocked) sleep 30 ;;
        *) exit 1 ;;
    esac
done
exit 124
