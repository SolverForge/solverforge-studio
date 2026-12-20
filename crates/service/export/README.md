# Run the exported optimizer

On Linux install Rust 1.95 or newer, Cargo, a C linker, a POSIX shell, GNU coreutils and jq. Cargo needs network access for any locked dependencies missing from its cache. Review the source and `MODEL.md` before building.

From this directory run `sh replay.sh`. It checks `SHA256SUMS`, builds in release mode with `Cargo.lock` and compares the engine description with `mapping.json`. With run data it also scores the saved plan, tests malformed input and runs a new search. A saved infeasible result can reproduce correctly. Reproduction alone does not make it usable.

## Check a plan

Run `sh check-plan.sh evaluate.json` with one evaluation request. Exit 0 means the model reports a feasible plan. Exit 2 with an evaluation means the plan breaks a hard rule. Treat every other failure as unknown. The model evaluator does not replace an independent business check.

## Solve another instance

Use `model.json` for the model identifier. `mapping.json` lists the rules and plan tables; for generated models follow the linked variable declarations. The schema files describe version 1 of the solve/evaluate envelope and individual output events. The selected model's Rust types define the contents of `plan`.

Supply one compact JSON request with `command` set to `solve`, `model` and `plan`. With data included, copy `solve.json` and change the input in the copy. Keep the original files intact.

```sh
sh solve.sh request.json > events.jsonl
jq -e 'select(.event=="done" and .status=="completed") | .plan' events.jsonl > fresh.json
jq -c --slurpfile plan fresh.json '.command="evaluate" | del(.termination) | .plan=$plan[0]' request.json > fresh-check.json
sh check-plan.sh fresh-check.json
```

Import `fresh.json` as a dataset for the same model in Studio and evaluate it before use. Keep the input, result and events private.
