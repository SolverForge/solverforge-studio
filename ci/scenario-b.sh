#!/usr/bin/env bash
# Linux acceptance run. The public X split is exploratory, never a private holdout.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
work=$root/target/studio-bc
out=${1:?new result directory required}
mkdir -p "$(dirname "$out")"
mkdir "$out"
out=$(realpath "$out")
data=$root/../solverforge-bench/list-variable/cvrp/data/X
cp "$work"/{baseline,lean,wide}.toml "$work/model/target/release/route-trial" "$work/hgs/hgs" "$root/target/debug/studio-dispatch" "$out/"
cp "$0" "$out/protocol.sh"

export LD_LIBRARY_PATH=$root/target/highs/lib
cd "$out"
train=(X-n502-k39 X-n599-k92 X-n716-k35 X-n916-k207)
protected=(X-n101-k25 X-n167-k10)
reserved=(X-n548-k50 X-n641-k35 X-n766-k71 X-n856-k95 X-n1001-k43)
seeds=(17 29 43 61 83)
for case_id in "${train[@]}" "${protected[@]}" "${reserved[@]}"; do
    cp "$data/$case_id.vrp" .
done
./studio-dispatch X-n502-k39.vrp routes input >pilot.in
STUDY_CONFIG=baseline.toml STUDY_SEED=41 STUDY_SECONDS=2 timeout 7 ./route-trial <pilot.in >pilot.baseline
timeout 7 ./hgs X-n502-k39.vrp pilot.sol -seed 41 -veh 501 -round 1 -log 0 -t 2
baseline=$(./studio-dispatch X-n502-k39.vrp routes check pilot.baseline | jq -e .cost)
hgs=$(./studio-dispatch X-n502-k39.vrp routes decode pilot.sol | jq -e .cost)
jq -n --argjson baseline "$baseline" --argjson hgs "$hgs" '{family:"CVRPLIB X, 500–1000 customers",hypothesis:"Removing both list ruin selectors lowers median paired cost on large X without worsening either protected median",pilot:{case:"X-n502-k39",seed:41,seconds:2,baseline:$baseline,hgs:$hgs},candidate:"lean",alternative:"wide: accepted count 32 instead of 4",selection:"candidate fixed before any trial; wide is training/protected only",custody:"public exploratory; no promotion",solverforge:"0.32.1",competitor:"HGS-CVRP 1a927955cd2861a29d978f0d359d6e647db9319c",nominal_s:5,credit_ms:5500,watchdog_s:10,threads:1,wall_cap_s:2400,cpu_cap_s:2400,memory_mib:3072,model_calls:0,tool_calls:0}' >contract.json
for split in train protected reserved; do
    declare -n cases=$split
    arms=(baseline hgs lean wide)
    if [[ $split == reserved ]]; then arms=(baseline hgs lean); fi
    for k in "${!cases[@]}"; do
        for i in "${!seeds[@]}"; do
            for j in "${!arms[@]}"; do
                printf '%s\t%s\t%s\t%s\n' "$split" "${cases[k]}" "${seeds[i]}" "${arms[(i+j+k)%${#arms[@]}]}"
            done
        done
    done
done >matrix.tsv

sha256sum -- contract.json protocol.sh matrix.tsv pilot.* *.vrp *.toml route-trial hgs studio-dispatch "$LD_LIBRARY_PATH/libhighs.so" >frozen.sha256
sha256sum frozen.sha256
export OMP_NUM_THREADS=1 OPENBLAS_NUM_THREADS=1
while read -r split name seed arm; do
    sha256sum --quiet -c frozen.sha256
    id=$name-$seed-$arm
    mkdir "$id"
    ./studio-dispatch "$name.vrp" routes input >"$id/input"
    fleet=$(jq '.nodes|length-1' "$id/input")
    op=check
    cmd=(./route-trial)
    if [[ $arm == hgs ]]; then
        op=decode
        cmd=(./hgs "$name.vrp" "$id/result" -seed "$seed" -veh "$fleet" -round 1 -log 0 -t 5)
    fi
    export STUDY_CONFIG=$arm.toml STUDY_SEED=$seed STUDY_SECONDS=5
    printf '%q ' "${cmd[@]}" >"$id/command"
    date -u +%FT%T.%NZ >"$id/started"
    rc=0
    /usr/bin/time -o "$id/usage" -f '%e %U %S %M' timeout -k 0.1 10 "${cmd[@]}" <"$id/input" >"$id/stdout" 2>"$id/stderr" || rc=$?
    read -r elapsed user sys rss < <(tail -n1 "$id/usage")
    if [[ $op == check ]]; then cp "$id/stdout" "$id/result"; fi
    state=error; cost=null
    if (( rc == 124 || rc == 137 )); then state=timeout
    elif (( rc == 0 )); then
        if ./studio-dispatch "$name.vrp" routes "$op" "$id/result" >"$id/checked" 2>"$id/diagnostic"; then
            state=valid; cost=$(jq .cost "$id/checked")
        else state=rejected; fi
    fi
    jq -nc --arg split "$split" --arg case "$name" --arg arm "$arm" --arg state "$state" --argjson seed "$seed" --argjson cost "$cost" --argjson elapsed "$elapsed" --argjson user "$user" --argjson sys "$sys" --argjson rss "$rss" --argjson rc "$rc" '{split:$split,case:$case,arm:$arm,seed:$seed,cost:$cost,state:$state,elapsed_s:$elapsed,cpu_s:($user+$sys),rss_kib:$rss,exit:$rc,credit:($state=="valid" and $elapsed<=5.5)}' >"$id/receipt"
    cat "$id/receipt" >>rows.jsonl
done <matrix.tsv
sha256sum --quiet -c frozen.sha256
jq -sr '.[]|[.split,.case,.seed,.arm]|@tsv' rows.jsonl >observed.tsv
diff -u matrix.tsv observed.tsv
sha256sum rows.jsonl >complete.sha256
