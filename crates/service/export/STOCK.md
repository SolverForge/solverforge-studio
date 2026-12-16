# SolverForge stock optimizer

`model.json` names the selected model. The four stock models share one native executable. Studio includes the complete upstream workspace so the model and its host build together. `PROVENANCE` records the upstream baseline. The root Cargo manifest and lockfile use Studio’s SolverForge 0.32.1 runtime instead of the upstream 0.31.1 pin.

On Linux, use Rust 1.95 or later with Cargo, a C linker, GNU coreutils and jq. Run `sh replay.sh` here. Cargo needs access to the locked crates on first build. The script verifies checksums, builds the release executable and asks it for the model description. A source-only export stops there. No Studio or agent is needed.

## Run data (only when selected)

Treat these files as private. They contain actual planning data. `model.json` records the effective settings, profile ID, expected score and feasibility. `solve.json` contains the input with parameters applied, weights, any freeze boundary and termination overrides. The request uses model defaults where overrides are absent. `evaluate.json` checks the saved assignment. `invalid.json` deliberately has the wrong plan type. The replay compares the saved score and feasibility, checks the invalid-plan error and starts a fresh search. A fresh search can find another score. This checks model consistency, not independent business feasibility or optimality.

## JSON Lines interface v1

From the export root, use `sh solve.sh solve.json > events.jsonl`. Send one request per process and keep stdin open after its newline: the host treats EOF as cancellation. The script holds this control pipe open until the host exits. Each output line is an event. A successful solve ends with `event: done`, `status: completed`, `score`, `feasible` and `plan`. To save the fresh plan for Studio dataset import, use `jq -e 'select(.event=="done" and .status=="completed") | .plan' events.jsonl > fresh.json`. Check the event status before using results. Evaluation returns `event: evaluated`; errors include `error.code` and `error.message`.

The selected model’s `models/<model>/src` defines its Rust plan types and constraints. The host implements the request contract. Keep measured travel data with routing plans; local road caches and download permissions are not exported. The export does not install or deploy a service.
