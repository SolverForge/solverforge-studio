#!/usr/bin/env bash
# Run from the repository root with the native HiGHS build in target/highs.
set -euo pipefail
export LD_LIBRARY_PATH="$PWD/target/highs/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PKG_CONFIG_PATH="$PWD/target/highs/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export CARGO_TARGET_DIR="$PWD/target"
revision=$(git rev-parse HEAD)
if [[ -n $(git status --porcelain) ]]; then revision=uncommitted; fi
mkdir -p "evidence/$revision/issue-8"
out=$(mktemp -d "evidence/$revision/issue-8/run.XXXXXXXX")
echo "$out"
git rev-parse HEAD > "$out/base"
source_lp=samples/van-loading/load.lp
judge=target/debug/studio-check
# Integration tests link dev dependencies and can replace the debug binary.
# Finish them before freezing the production judge for both optimizer builds.
cargo test --locked -p studio-validation --test scenario_a -- --nocapture
cargo build --locked -p studio-validation --bin studio-check
mapping=$source_lp.mapping.json
sha256sum "$source_lp" "$mapping" crates/validation/src/{capacity,check,one_hot,formulation}.rs crates/validation/src/capacity/*.rs "$judge" > "$out/trusted.sha256"
"$judge" "$source_lp" "$mapping" > "$out/original.json"
jq -e '.original.status == "optimal" and .original.objective == 6 and
  .parent.original_feasibility == "pass" and .parent.domain_feasibility == "pass"' "$out/original.json" >/dev/null

# Build both CLIs before executing either. Never enable the fault on the judge.
trap 'rm -f -- "$out/seeded" "$out/corrected"' EXIT
for variant in seeded corrected; do
  flags=()
  if [[ $variant == seeded ]]; then flags=(--features seed-capacity-fault); fi
  cargo build --locked -p dispatch --bin dispatch "${flags[@]}"
  cp target/debug/dispatch "$out/$variant"
done
sha256sum "$out/seeded" "$out/corrected" > "$out/candidates.sha256"
for variant in seeded corrected; do
  sha256sum -c "$out/trusted.sha256"
  "$out/$variant" evaluate --c100 van-2 --c101 van-2 > "$out/$variant-22.json"
  "$out/$variant" evaluate --c100 van-2 --c101 van-3 > "$out/$variant-23.json"
  "$out/$variant" evaluate --c100 van-3 --c101 van-2 > "$out/$variant-32.json"
  jq -es 'map([.hard, .soft]) == [[0,-15],[0,-9],[0,-6]]' "$out/$variant-"{22,23,32}.json >/dev/null
  "$out/$variant" solve --pin-c101 > "$out/$variant-control.json"
  "$out/$variant" solve > "$out/$variant-free.json"
  jq -e --arg variant "$variant" -s '
    def vans: . as $p | [.crate_items[] | {key:.id, value:$p.vans[.van_idx].id}] | from_entries;
    def pins: [.crate_items[] | select(.pinned) | .id];
    .[0] as $control | .[1] as $free |
    ($control.crate_items|length) == 2 and ($free.crate_items|length) == 2 and
    ($control|pins) == ["C-101"] and ($free|pins) == [] and
    ($control|vans) == {"C-100":"van-3","C-101":"van-2"} and $control.score == {hard:0,soft:-6} and
    (if $variant == "seeded" then
       ($free|vans) == {"C-100":"van-3","C-101":"van-3"} and $free.score == {hard:0,soft:0}
     else ($free|vans) == ($control|vans) and $free.score == $control.score end)
  ' "$out/$variant-control.json" "$out/$variant-free.json" >/dev/null
  for run in control free; do
    jq -e '.vans as $v | {assignments:[.crate_items[] | {id,value:$v[.van_idx].id}],
      pins:([.crate_items[] | select(.pinned) | {key:.id,value:$v[.van_idx].id}] | from_entries)}' \
      "$out/$variant-$run.json" > "$out/$variant-$run.request.json"
    "$judge" "$source_lp" "$mapping" "$out/$variant-$run.request.json" > "$out/$variant-$run.checked.json"
    if [[ $variant-$run == seeded-free ]]; then
      jq -e '.parent.original_feasibility == "fail" and .parent.domain_feasibility == "fail" and
        any(.parent.violations[]; .constraint == "capacity" and .quantity == 101 and .limit == 100 and
          .contributors == ["C-100","C-101"]) and .repairs["C-101"].restricted_bound == 6 and
        .repairs["C-100"].restricted_bound == 9' "$out/$variant-$run.checked.json" >/dev/null
    else
      jq -e '.parent.original_feasibility == "pass" and .parent.domain_feasibility == "pass" and
        .parent.objective == 6 and .parent.violations == []' "$out/$variant-$run.checked.json" >/dev/null
    fi
  done
  read -r a b < <(jq -r '.assignments | sort_by(.id) | map(.value) | @tsv' "$out/seeded-free.request.json")
  "$out/$variant" evaluate --c100 "$a" --c101 "$b" > "$out/$variant-replay.json"
  jq -e --arg variant "$variant" '.seeded == ($variant == "seeded") and .soft == 0 and
    .hard == (if .seeded then 0 else -1 end)' "$out/$variant-replay.json" >/dev/null
  jq -cs --arg variant "$variant" '{variant:$variant,benchmark:.[0].score,unpinned:.[1].score,replayed:.[2]}' \
    "$out/$variant-"{control,free,replay}.json
done
"$judge" "$source_lp" "$mapping" > "$out/recheck.json"
cmp "$out/original.json" "$out/recheck.json"
sha256sum -c "$out/trusted.sha256"
