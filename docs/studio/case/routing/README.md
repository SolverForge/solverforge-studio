# Routing investigations

Open a project folder in Studio and choose **Experiments → Plan investigation**. A folder can contain `experiment.study.json` as a starting contract. The native editor also works without a contract: choose a baseline and variant from the .study.toml files, select cases and set the trial and total time limits. Preview the matrix, freeze it and run the open trials. The hypothesis, HGS comparison, protected cases and confidence intervals are optional for ordinary comparisons. Studio snapshots root-level `*.study.vrp`, `*.study.csv` and `*.study.toml` files alongside the existing formulation inputs. Use training and protected cases for ordinary comparisons. To reserve cases for later evaluation, optionally list their lowercase SHA-256 digests in `holdout` and keep their files outside the project. Reserving a digest prevents selection on those cases in Studio; it does not restrict filesystem access.

Hermes owns agent isolation, path access, approvals and model and tool budgets. Studio requires no separate account and applies the same solver and judge limits to desktop and MCP jobs. Existing frozen studies retain their original evidence. Editing a copy drops obsolete agent settings.

Studio captures installed worker and judge identities when `versions` is empty. Each SolverForge arm uses its configuration filename without `.study.toml`. For planning with external builds, supply distinct SHA-256 identities in `versions`. Set `files` to the permitted extra input names, excluding cases. Use one or more distinct integer seeds. Reserved evaluations require at least five, protected cases and both statistical checks. `budget` uses milliseconds for each trial, total wall time and aggregate CPU; memory and disk are in MiB. The matrix rotates the first arm across cases and seeds. Preview separately counts sealed trials; it does not fetch private data. Freeze stores the reviewed matrix against the current project revision without launching any jobs. Reopening the editor restores the latest frozen plan for that revision. Edit a copy to compare another hypothesis.

## Pool routes in an installed Linux study

Use a construction profile such as `lean.toml` as `baseline.study.toml`,
`improve.toml` as `improve.study.toml` and a CVRPLIB X case as `x.study.vrp`.
In Plan investigation choose **Pool baseline routes with HiGHS**, enter seeds
`1,2,3,4,5`, preview, freeze and run. The equivalent contract sets `hybrid: true`
with one or more variants, 2–32 seeds and no external competitor.
You can reserve cases to evaluate the selected variant later. Each case runs
all parents before improvement. Each improvement uses a one-second restricted
master within the same investigation budget. A missing checked parent stops
pooling. The best feasible parent remains available if repair fails.

Choose **Compare costs → Evidence**. Branch times include staging, validation
and all parent generation for a pooled start. Branches share parents, so use
the aggregate CPU figure rather than summing branches. Reported target times
are relative to the start of the worker. The judge checks final plans and saved route
snapshots. A score update alone does not establish a checked plan.
The pool gap applies to the starting solution over the available routes. It
does not bound the full instance or the subsequent local search.

**Export report** saves the matrix, hashes, configurations, comparison and
replay arguments under `reports/<sha256>.json` in Studio's data directory.
`solverforge_studio_study_export` returns the same file and checksum.
Pass `replay.arguments` to `solverforge_studio_study_compare`
in the original project. For a checked plan replace `candidate` with its
`ordinal` and call `solverforge_studio_study_plan`. The `master` record links
route origins to parent ordinals, seeds and builds. Save findings with their
conditions and contrary evidence. Superseding a finding retains its report.

For explicit resource limits use `studio-dispatch CASE routes pool-limited
LIMITS LP SECONDS PLAN...` and `studio-dispatch CASE routes verify-pool-limited
LIMITS RECORD PLAN...` with the same ordered parents. `LIMITS` contains `fleet`
and `occupancy`, an array of `{slot, available, tours}`. Each listed ordered
tour uses one unit in that slot. Use the same customer numbering as the plans.
The native CVRP study uses interchangeable vehicles without extra slots.

## Evaluate reserved cases on Linux

Keep each reserved VRP file under `reserved/<lowercase-sha256>.vrp` in the Studio data directory, outside the project. Finish the open trials, choose the variant, then **Freeze candidate**. Only **Evaluate reserved cases** starts the second phase. The service streams each case into the trial scratch directory and checks its digest before decoding. It uses the original deadline, CPU allowance, disk allocation and journal. A failed trial stays in the matrix. Correcting a file rejected before launch does not repeat completed trials.

For MCP, call `solverforge_studio_study_evaluate` with `revision`, `review`, `selection` (the selection artifact digest), `ordinal` (`frozen.reserved.next`) and a unique `request_id`. Poll `study_sources`. `frozen.coverage` remains the frozen open evidence; `frozen.reserved` records the rotated evaluation. Compare costs shows the reserved split only for the frozen candidate. These are local results. No claim of external secrecy or automatic promotion follows from a digest match.

## Install the optional Linux routing workers

Use the two trusted executables from the preparation step below. From the extracted Linux bundle, run `./install.sh install --routing /absolute/path/to/route-trial /absolute/path/to/hgs`. The installer copies them beside the service before activating the build. Repeat this option on upgrade. Rollback restores the previous build with its own workers. A standard install supports planning without these optional executables.

Execution requires a systemd user manager with syscall filtering, `/usr/bin/bwrap` and the Linux `/usr/lib64` runtime layout. Check the installed files with `(cd ~/.local/opt/solverforge-studio/current/bin && sha256sum -c ../routing.sha256)`. Review the captured hashes before freezing. Use the `studio-dispatch` and `hgs` hashes directly for the judge and competitor. For each SolverForge arm, hash the lowercase `route-trial` digest, a colon and the lowercase digest of the exact allowed `.study.toml` file, without a trailing newline. A changed binary or configuration requires a new review.

The preview deducts selected input bytes. At launch the service also reserves space for the actual executable copies. Temporary cases, configurations, converted inputs and candidate plans share the remaining allowance with worker output and judge files. Removing a temporary file frees its reservation; retained worker output stays charged after restart. Linux reserves one eighth of the post-input allowance (rounded down to a block) for SQLite, twice that amount for rollback and alignment, and sixteen blocks for scratch and control files. Each writer enforces the database page cap. This does not meter filesystem metadata or snapshots.

Linux x86-64 and little-endian AArch64 workers use a seccomp filter after sandbox setup. A worker cannot fork another address space; its helper threads share a single virtual memory limit and one logical CPU. The independently launched judge runs without child processes or helper threads. These limits apply even without a delegated memory controller. They do not measure total resident memory including the service and sandbox. The unit denies changes to CPU affinity and allows at most 16 tasks including sandbox processes. This limits parallel execution, not the number of threads to one.

Use **Run next trial** to inspect one attempt, or **Run open trials** to continue unattended. The preview reserves the full watchdog per trial. If the remaining allowance cannot fund another reservation, the editor shows the limiting resource and retains checked results. Worker, judge and preparation CPU draw from the same allowance. Preparation includes verifying and copying executables, loading frozen inputs and writing plans for the judge. Failed build checks consume CPU without spending a seed. Allow headroom above the watchdog for preparation and input conversion. Older journals retain only the measurements recorded at execution. Sealed rows are never run by these controls.

## Linux acceptance runs

From the repository root with the native HiGHS build installed in `target/highs`, run `bash ci/prepare-routing.sh` once into an absent `target/studio-bc`. This requires sibling `vrp-benchmark` and `solverforge-bench` checkouts with the revisions in that script. It exports the generated model without changing either checkout. The adapter loads the chosen TOML at runtime. Distances are EUC_2D, rounded separately per edge. Each customer can have a dedicated vehicle; `k` in an X filename is not a fleet constraint in this experiment.

Use a free logical CPU in place of `10` if necessary. Run sequentially, with fresh output directories. Each command below consumes local compute.

```sh
systemd-run --user --pipe --wait -p RuntimeMaxSec=2398s -p TimeoutStopSec=1s -p CPUQuota=100% -p MemoryMax=3G -p TasksMax=32 -p LimitFSIZE=256M --working-directory="$PWD" taskset -c 10 bash ci/scenario-b.sh evidence/paired-new
(cd evidence/paired-new && sha256sum --quiet -c frozen.sha256 && sha256sum -c complete.sha256)
LD_LIBRARY_PATH="$PWD/target/highs/lib" PKG_CONFIG_PATH="$PWD/target/highs/lib/pkgconfig" cargo run --locked -p studio-validation --example paired_routes -- evidence/paired-new >evidence/paired-new/report.json
systemd-run --user --pipe --wait -p RuntimeMaxSec=110s -p TimeoutStopSec=1s -p CPUQuota=100% -p MemoryMax=3G --working-directory="$PWD" taskset -c 10 bash ci/scenario-c.sh evidence/hybrid-new
```

Scenario B uses public X data throughout. The reserved split is exploratory. The nominal limit is five seconds; HGS uses a CPU timer and SolverForge a wall timer. The parent records process wall time and CPU separately. Valid results above 5.5 seconds receive no credit. The ten-second watchdog contains stalled attempts. The report checks original routes against the instance before comparing costs. A negative percentage means lower cost than the named baseline. Each case contributes its median paired percentage; the interval resamples those case medians. Incomplete cases remain visible and do not supply a five-seed effect.

Scenario C uses a reduction of X-n101-k25 (depot and customers 1–10, unchanged capacity and demands) for a cold full HiGHS solve. The larger case uses only a restricted master. Each vehicle is interchangeable and occupied for one tour. The master cannot certify global optimality. Parent indices in `origins` are zero-based in seed order 1–5. `usage.tsv` records case, phase, wall seconds, user seconds, system seconds, maximum RSS in KiB and exit status; the false-bound control must exit nonzero. `master.json` separates build, solve and reconstruction time. The ablations reuse the same five generated solutions; elapsed times for each branch include their generation once. `from-selected.raw` and `from-best.raw` retain the starting routes and the native search events. Compare them with the independent checks before interpreting cost changes.
