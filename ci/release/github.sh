#!/usr/bin/env bash
set -euo pipefail
repo=SolverForge/solverforge-studio
sha=${1:?candidate}
driver=${2:?workflow commit}
state=${3:?receipts}
cd "$(git rev-parse --show-toplevel)"
receipt=$state/github
if [[ ! -s $receipt ]]; then
    if [[ -n ${QUALIFICATION_RUN:-} ]]; then
        id=$QUALIFICATION_RUN
    else
        url=$(gh workflow run distribution.yml -R "$repo" --ref master -f candidate="$sha")
        id=${url##*/}
    fi
    [[ $id =~ ^[0-9]+$ ]]
    echo "$id" > "$receipt"
fi
id=$(<"$receipt")
[[ $id =~ ^[0-9]+$ ]]
for _ in {1..360}; do
    run=$(gh api "repos/$repo/actions/runs/$id") || { sleep 30; continue; }
    workflow=$(jq -er --arg sha "$sha" 'select(.event=="workflow_dispatch" and .path==".github/workflows/distribution.yml" and .display_title==("Qualify "+$sha)) | .head_sha' <<<"$run")
    # A rehearsal may be promoted only if its exact workflow landed unchanged.
    git merge-base --is-ancestor "$workflow" "$driver"
    git merge-base --is-ancestor "$sha" "$workflow"
    git diff --exit-code "$workflow" "$driver" -- .github/workflows
    attempt=$(jq -r .run_attempt <<<"$run")
    echo "GitHub $id attempt $attempt: $(jq -r '.status,.conclusion' <<<"$run" | xargs)"
    if [[ $(jq -r .status <<<"$run") != completed ]]; then sleep 30; continue; fi
    jobs=$(gh api "repos/$repo/actions/runs/$id/jobs?filter=latest&per_page=100")
    if jq -e '.conclusion=="success"' <<<"$run" >/dev/null; then
        jq -e '([.jobs[].name]|sort)==(["gate","linux","windows / native","macos / native","msi","installed-windows","attest"]|sort) and all(.jobs[];.conclusion=="success")' <<<"$jobs" >/dev/null
        echo "$workflow" > "$state/signer"
        exit 0
    fi
    # Never retry test failures or explicit cancellations as capacity problems.
    (( attempt < 3 )) || exit 1
    job=$(jq -er '[.jobs[] | select(.conclusion!="success" and .conclusion!="skipped")] | select(length==1) | .[0].id' <<<"$jobs")
    gh api "repos/$repo/check-runs/$job/annotations" | jq -e 'any(.[]; .message|test("not acquired by (a )?runner|lost communication with the server|hosted runner encountered an error";"i"))' >/dev/null
    gh run rerun "$id" -R "$repo" --job "$job"
    sleep 60
done
exit 124
