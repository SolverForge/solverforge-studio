#!/usr/bin/env bash
# Each branch includes its share of generation, decoding and validation in its time.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
work=$root/target/studio-bc
out=${1:?new result directory required}
mkdir -p "$(dirname "$out")"
mkdir "$out"
cp "$work"/{lean,improve}.toml "$work/model/target/release/route-trial" "$root/target/debug/studio-dispatch" "$out/"
cp "$root/docs/studio/case/routing/reduced.vrp" "$root/../solverforge-bench/list-variable/cvrp/data/X/X-n101-k25.vrp" "$0" "$out/"
export LD_LIBRARY_PATH=$root/target/highs/lib
cd "$out"
sha256sum -- *.vrp *.toml scenario-c.sh route-trial studio-dispatch "$LD_LIBRARY_PATH/libhighs.so" >frozen.sha256
measure() {
    local phase=$1
    shift
    /usr/bin/time -a -o usage.tsv -f "$case_id\t$phase\t%e\t%U\t%S\t%M\t%x" "$@"
}
judge() { measure "$1" ./studio-dispatch "$case_id.vrp" routes "$@"; }
trial() {
    local config=$1 seed=$2 seconds=$3 dest=$4
    STUDY_CONFIG=$config.toml STUDY_SEED=$seed STUDY_SECONDS=$seconds measure "$dest:$config:$seed:$seconds" ./route-trial >"$dest.raw"
    judge check "$dest.raw" >"$dest.json"
}
for case_id in reduced X-n101-k25; do
    mkdir "$case_id"
    start=$(date +%s%N)
    judge input >"$case_id/input"
    trial lean 1 7 "$case_id/alone" <"$case_id/input"
    alone=$((($(date +%s%N)-start)/1000000))
    if [[ $case_id == reduced ]]; then
        judge full reduced.lp 7 >reduced/full.json
        jq -e '.scope=="full_instance" and .status=="optimal" and .bound==.plan.cost' reduced/full.json >/dev/null
    fi
    start=$(date +%s%N)
    judge input >"$case_id/input"
    sources=()
    for seed in 1 2 3 4 5; do
        trial lean "$seed" 1 "$case_id/$seed" <"$case_id/input"
        sources+=("$case_id/$seed.json")
    done
    jq -s 'min_by(.cost)' "${sources[@]}" >"$case_id/best.json"
    generation_end=$(date +%s%N)
    sha256sum -- "${sources[@]}" >"$case_id/parents.sha256"
    judge pool "$case_id/master.lp" 1 "${sources[@]}" >"$case_id/master.json"
    jq -e '.scope=="restricted_pool" and (has("bound")|not) and .plan.cost<=.fallback_cost' "$case_id/master.json" >/dev/null
    judge verify-pool "$case_id/master.json" "${sources[@]}" >"$case_id/selected.json"
    pool_end=$(date +%s%N)
    jq '.scope="full_instance"' "$case_id/master.json" >"$case_id/false-claim.json"
    if judge verify-pool "$case_id/false-claim.json" "${sources[@]}" 2>"$case_id/rejection"; then exit 1; fi
    grep -q 'only establishes a restricted bound' "$case_id/rejection"
    for source in selected best; do
        t=$(date +%s%N)
        plan=$case_id/$source.json
        judge input "$plan" | trial improve 6 1 "$case_id/from-$source"
        jq -e --slurpfile p "$plan" '.initial==$p[0] and .trace[0][1]==0 and .trace[0][2]==.initial.cost and .cost<=.initial.cost' "$case_id/from-$source.raw" >/dev/null
        local_ms=$((($(date +%s%N)-t)/1000000))
        printf '%s\t%s\t%s\n' "$case_id" "$source" "$local_ms" >>local.tsv
    done
    sha256sum --quiet -c "$case_id/parents.sha256"
    jq -nc --arg case "$case_id" --argjson alone "$alone" --argjson generation "$(((generation_end-start)/1000000))" --argjson pool "$(((pool_end-start)/1000000))" --slurpfile times <(jq -Rsc 'split("\n")|map(select(length>0)|split("\t")|.[2]|tonumber)|.[-2:]' local.tsv) --slurpfile a "$case_id/alone.json" --slurpfile m "$case_id/master.json" --slurpfile h "$case_id/from-selected.json" --slurpfile b "$case_id/from-best.json" '{case:$case,budget_ms:8000,cost:{alone:$a[0].cost,multistart:$m[0].fallback_cost,pool:$m[0].plan.cost,hybrid:$h[0].cost,without_master:$b[0].cost},elapsed_ms:{alone:$alone,generation:$generation,pool:$pool,hybrid:($pool+$times[0][0]),without_master:($generation+$times[0][1])},mixed:$m[0].mixed,restricted_bound:$m[0].restricted_bound}' >>rows.jsonl
done
jq -se 'length==2 and all(.[];([.elapsed_ms[]]|max) <= .budget_ms) and any(.[];.mixed)' rows.jsonl
sha256sum --quiet -c frozen.sha256
