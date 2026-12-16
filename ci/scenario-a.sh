#!/usr/bin/env bash
# Run from the repository root with the native HiGHS build in target/highs.
set -euo pipefail
export LD_LIBRARY_PATH="$PWD/target/highs/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export PKG_CONFIG_PATH="$PWD/target/highs/lib/pkgconfig${PKG_CONFIG_PATH:+:$PKG_CONFIG_PATH}"
export CARGO_TARGET_DIR="$PWD/target"
revision=$(git rev-parse HEAD)
if [[ -n $(git status --porcelain) ]]; then revision=uncommitted; fi
mkdir -p "evidence/$revision/E2"
out=$(mktemp -d "evidence/$revision/E2/run.XXXXXXXX")
echo "$out"
git rev-parse HEAD > "$out/base"
source_lp=docs/studio/case/load.lp
judge=target/debug/studio-dispatch
cargo build --locked -p studio-validation --bin studio-dispatch
sha256sum "$source_lp" docs/studio/case/load.lp.mapping.json crates/validation/src/{dispatch,mapping}.rs "$judge" > "$out/trusted.sha256"
"$judge" "$source_lp" > "$out/original.json"
jq -e '.seeded == false and .parent.loads == [98,101] and
  .parent.report.original_feasibility == "fail" and .parent.report.domain_feasibility == "fail" and
  .parent.report.violations[0].constraint == "van-3: 101 > 100 crates" and
  .repairs["C-101"].restricted_bound == 6' "$out/original.json" >/dev/null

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
  # Re-evaluate the *same* failing plan even after the corrected search avoids it.
  read -r a b < <(jq -r '.vans as $v | [.crate_items | sort_by(.id)[] | $v[.van_idx].id] | @tsv' "$out/seeded-free.json")
  jq -e --arg a "$a" --arg b "$b" '.parent.candidate.assignments |
    .["C-100"].normalized == $a and .["C-101"].normalized == $b' "$out/original.json" >/dev/null
  "$out/$variant" evaluate --c100 "$a" --c101 "$b" > "$out/$variant-replay.json"
  jq -e --arg variant "$variant" --slurpfile trusted "$out/original.json" '
    .seeded == ($variant == "seeded") and .soft == 0 and
    .hard == (if .seeded then 0 else $trusted[0].parent.score.hard end) and
    $trusted[0].parent.score.hard == -1' "$out/$variant-replay.json" >/dev/null
  jq -cs --arg variant "$variant" '{variant:$variant,benchmark:.[0].score,unpinned:.[1].score,replayed:.[2]}' \
    "$out/$variant-"{control,free,replay}.json
done
cargo test --locked -p studio-validation --test scenario_a -- --nocapture
"$judge" "$source_lp" > "$out/recheck.json"
cmp "$out/original.json" "$out/recheck.json"
sha256sum -c "$out/trusted.sha256"
