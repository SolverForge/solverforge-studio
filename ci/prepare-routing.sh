#!/usr/bin/env bash
# Build isolated workers without changing either source checkout.
set -euo pipefail
root=$(git rev-parse --show-toplevel)
work=$root/target/studio-bc
case_dir=$root/docs/studio/case
vrp=f821363c9fa91f3f3a3bdf6312ea1e1468681af5
bench=cf714be7086d4cabeb47bec4240b988ba35ba685
hgs=1a927955cd2861a29d978f0d359d6e647db9319c
test "$(git -C "$root/../solverforge-bench" rev-parse HEAD)" = "$bench"
git -C "$root/../solverforge-bench" diff --exit-code HEAD -- list-variable/cvrp/data/X
mkdir -p "$root/target"
mkdir "$work"
mkdir "$work/model"
git -C "$root/../vrp-benchmark" archive "$vrp:cvrp" | tar -xf - -C "$work/model"
(
    cd "$work/model"
    patch --batch -p1 <"$case_dir/cvrp.patch"
    mkdir -p src/bin
    cp "$case_dir/route-trial.rs" src/bin/
    cp "$case_dir/routing/Cargo.lock" .
    solverforge check
    cargo build --locked --release --bin route-trial
)
# The frozen worker configurations were hashed without a final newline.
for config in "$case_dir"/routing/*.toml; do
    printf '%s' "$(<"$config")" >"$work/${config##*/}"
done
git init -q "$work/competitor"
git -C "$work/competitor" fetch --depth=1 https://github.com/vidalt/HGS-CVRP.git "$hgs"
git -C "$work/competitor" checkout --detach "$hgs"
cmake -S "$work/competitor" -B "$work/hgs" -DCMAKE_BUILD_TYPE=Release
cmake --build "$work/hgs" --target bin -j3
export LD_LIBRARY_PATH=$root/target/highs/lib PKG_CONFIG_PATH=$root/target/highs/lib/pkgconfig
cargo build --locked -p studio-validation --bin studio-dispatch
