# Dispatch v1: two extra crates

This fixed instance asks which van should carry C-100 and C-101. Both vans hold 100 crates. Van 2 starts with 98 and adds 9 minutes for C-100 or 6 for C-101. Van 3 starts with 99 and adds no time. Each crate needs exactly one van. Sending both to Van 3 takes its load to 101. Of the feasible plans, sending only C-101 to Van 2 costs the least: six minutes.

`load.lp` and `load.lp.mapping.json` identify the original formulation and decisions. The generated SolverForge model uses the standard data in `dispatch/src/data` and the one-second search limit in `dispatch/solver.toml`. Changing the LP alone does not change the compiled model. The only optional input is `--pin-c101`, which fixes C-101 to Van 2. Do not enable the fault-injection feature used by the benchmark.

## Build and replay

Use Rust 1.95 or later with Cargo and a C linker. The first build needs the locked crates from crates.io or a populated Cargo cache. On Linux, run `sh replay.sh` from this directory. It verifies checksums, builds and tests both programs, compares the full checked result with the saved result, checks the pinned run and requires the specific Van 3 overload diagnostic. It keeps generated plans in a temporary directory.

To keep the output files for import into Studio, run these steps manually in a fresh copy:

```sh
sha256sum -c SHA256SUMS
cargo build --locked
cargo test --locked --workspace
target/debug/dispatch solve > fresh.json
target/debug/dispatch-check < fresh.json
target/debug/dispatch-check < known.json
if target/debug/dispatch-check < overloaded.json; then exit 1; fi
target/debug/dispatch solve --pin-c101 > pinned.json
target/debug/dispatch-check --pin-c101 < pinned.json
```

To import into Studio, extract the checked request with jq. In Check, import `request.json` or `pinned-request.json` against the original formulation and mapping. Studio rechecks the assignments and pins without replacing the active plan.

```sh
target/debug/dispatch-check < fresh.json > fresh.check
jq -e .request fresh.check > request.json
target/debug/dispatch-check --pin-c101 < pinned.json > pinned.check
jq -e .request pinned.check > pinned-request.json
```

The first two checks should report `valid: true`, six minutes and the same assignments. The overload must exit nonzero and name both contributors. The independent checker uses the original business facts and never calls the optimizer. Its report leaves the mathematical solver verdict and implementation agreement unknown: it does not run HiGHS or prove optimality.

## Integration targets

For a single run, use the `dispatch` CLI above. For a Rust application, add the `dispatch` directory as a path dependency and keep the workspace together. Build the default plan with `dispatch::data::generate(dispatch::data::default_demo_data())`, then await `dispatch::solver::SolverService::solve_once(plan)` inside a Tokio runtime. `dispatch::assignment::evaluate` takes a slice of `(crate ID, van ID)` string pairs and returns the SolverForge score without running search.

For other languages, start `target/debug/dispatch-service` as a child process. Write one UTF-8 JSON object per line to stdin (64 KiB including newline). Read one flushed JSON reply per line from stdout. Requests run sequentially. Close stdin to stop. No listening port or deployment is required.

```jsonl
{"version":1,"id":"a","operation":{"op":"solve","pin_c101":false}}
{"version":1,"id":"b","operation":{"op":"evaluate","c100":"van-3","c101":"van-3"}}
{"version":1,"id":"c","operation":{"op":"replay","assignments":[{"id":"C-100","value":"van-3"},{"id":"C-101","value":"van-3"}]}}
```

Replay evaluates the supplied assignment by business ID without moving any crate. It returns `result.score` and `result.seeded` (whether the demonstration fault was compiled in). Missing, repeated or unknown decisions are errors.

Replies contain `version: 1`, the nonempty string `id` and either `result` or `error`. Malformed or oversized requests return a null ID. The ID correlates replies; repeating a solve starts a new search. Save `result.plan` from a solve as JSON for the independent checker. Evaluation returns `result.score` with `hard` and `soft`; the second request above has a negative hard score because Van 3 is overloaded.

## Plan JSON v1

`known.json` is a complete example. A plan contains `vans` in slot order (Van 2, Van 3), `crate_items` in either order and `score` with integer `hard` and `soft`. Each van has a fixed string `id` and `name`, integer `start_load`, `capacity` and zero-based `slot`. Each crate has a unique string `id`, fixed integer `minutes`, Boolean `pinned` and zero-based integer `van_idx` into `vans`. For a valid solution `hard` is zero and `soft` is negative travel minutes. The checker reads one JSON document up to 64 KiB from stdin. Exit zero means accepted. The JSON result includes the normalized candidate keyed by business ID. Malformed input or changed facts produce a diagnostic on stderr and a nonzero exit.
