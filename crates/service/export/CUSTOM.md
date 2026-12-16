# Registered SolverForge optimizer

`model.json` identifies the model and the reviewed source digest. `model/src/domain` defines the plan and decisions; `model/src/constraints` defines the rules. `model/solver.toml` supplies search defaults. The adapter in `src/main.rs` connects this library to the pinned host in `runtime/host`. The root `Cargo.lock` is the lockfile from the Studio build. The host license does not grant rights to the custom model. Check `model/` for its license and confirm permission before sharing.

Review the code before building. On Linux with Rust 1.95 or later, Cargo, a C linker, jq and GNU coreutils, run `sh replay.sh` here. Cargo needs the locked crates cached or network access on first build. No Studio, Hermes or provider account is required. A source-only export verifies the manifest, builds and describes the model. Embedded seed data is part of the source.

When run data is included, `evaluate.json` carries the saved plan and `solve.json` the starting instance, including effective overrides. Keep them private. Replay checks the saved score and feasibility against `model.json`, verifies the malformed plan in `invalid.json` is refused and starts a fresh search. Scores can differ between searches. The evaluator uses the model's rules, not an independent business audit or optimality proof.

## JSON Lines v1

Run `sh solve.sh solve.json > events.jsonl` with a single-line request. The script keeps stdin open because EOF cancels search. Successful completion emits `event: done`, `status: completed`, `score`, `feasible` and `plan`. Extract the plan for Studio dataset import with `jq -e 'select(.event=="done" and .status=="completed") | .plan' events.jsonl > fresh.json`. To evaluate a plan, replace the `plan` field in a copy of `evaluate.json` and pipe that request to `cargo run --locked --release`. Check for `event: evaluated` or `event: error` with `error.code` and `error.message`.
