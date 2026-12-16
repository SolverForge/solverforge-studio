# Routing investigations

Open a project folder in Studio and choose **Experiments → Plan investigation**. A folder can contain `experiment.study.json` as a starting contract. The hypothesis has its own field; the remaining contract is editable JSON. Studio snapshots root-level `*.study.vrp`, `*.study.csv` and `*.study.toml` files alongside the existing formulation inputs. Use only training and protected data here. Keep holdout files outside the project. Enter their lowercase SHA-256 digests and name the custodian. A digest alone does not establish independent custody.

Name the baseline, competitor, variants and judge. In `versions`, assign each name a distinct SHA-256 of its build including configuration. Set `files` to the permitted extra input names, excluding cases. Choose five distinct integer seeds. `budget` uses milliseconds for each trial, total wall time and aggregate CPU; memory and disk are in MiB. The matrix rotates the first arm across cases and seeds. Preview separately counts sealed trials; it does not fetch private data. Freeze stores the reviewed matrix against the current project revision without launching any jobs. Reopening the editor restores the latest frozen plan for that revision. Edit a copy to compare another hypothesis.

## Install the optional Linux routing workers

Use the two trusted executables from the preparation step below. From the extracted Linux bundle, run `./install.sh install --routing /absolute/path/to/route-trial /absolute/path/to/hgs`. The installer copies them beside the service before activating the build. Repeat this option on upgrade. Rollback restores the previous build with its own workers. A standard install supports planning without these optional executables.

Execution requires a systemd user manager with syscall filtering, `/usr/bin/bwrap` and the Linux `/usr/lib64` runtime layout. Check the installed files with `(cd ~/.local/opt/solverforge-studio/current/bin && sha256sum -c ../routing.sha256)`. Compare the hashes to the trusted builds before freezing. Use the `studio-dispatch` and `hgs` hashes directly for the judge and competitor. For each SolverForge arm, hash the lowercase `route-trial` digest, a colon and the lowercase digest of the exact allowed `.study.toml` file, without a trailing newline. A changed binary or configuration requires a new review.

The preview deducts selected input bytes. At launch the service also reserves space for the actual executable copies. Temporary cases, configurations, converted inputs and candidate plans share the remaining allowance with worker output and judge files. Removing a temporary file frees its reservation; retained worker output stays charged after restart. These are payload sizes, excluding SQLite and filesystem overhead.

The worker and its helper threads share one logical CPU. The unit denies changes to CPU affinity and allows at most 16 tasks including sandbox processes. This limits parallel execution, not the number of threads to one.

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
