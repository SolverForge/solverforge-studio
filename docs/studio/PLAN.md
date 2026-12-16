# SolverForge Studio · Product and implementation plan

**The practitioner owns the mathematics. SolverForge does the search. Studio makes the result answerable to the original model.**

Execution specification · Linux, Windows, macOS · native desktop · Rust + Qt Quick · project root `~/dev/solverforge/solverforge-studio`.

Read this file in order. Sections 1–8 define behavior, section 9 is the work queue, section 10 is the release examination. The images are art direction. When an image disagrees with a rule, implement the rule. The checked-in capacity case is executable; the application and its acceptance gates are work to build. Do not mark a feature complete because a dependency exists.

## 1. What must be possible

At Optimization4All on 11 December 2026 (Q&A 00:53:56–01:00:04), Siva Visvesvaran described a practical trust problem. His colleagues know how to write mathematics, devise metaheuristics and inspect a formulation. If an agent builds a fast implementation they cannot read, how can they tell that it solves the problem they wrote down? His follow-up suggested keeping a validated model in the language the practitioner trusts, establishing a benchmark and testing the faster implementation against it.

**Code is getting cheaper. Correctness isn’t.** Give an operations researcher the engineering capacity to try an idea, challenge it and ship it without first becoming a Rust programmer. They may already know precisely which moves, decomposition or relaxation they want. Record those decisions as requirements, not suggestions for the agent to rediscover.

The persistent unit is a project. A project can outlive every conversation, provider, solver build and failed experiment. Start a session in an existing folder, inspect a paper or formulation, import a dataset, or open a working example without an agent. Never require conversion to a universal model language.

### Five ordinary requests

| Practitioner asks | Studio must deliver |
|---|---|
| “This JuMP model takes 45 minutes. Can I get a feasible answer in 30 seconds?” | Reproduce the baseline; identify where time goes; inspect relaxation, symmetry and bounds; test a reformulation or specialized SolverForge model. Return the best independently checked result against the deadline. Keep the existing method if it wins. |
| “Implement regret insertion and compare three removal operators.” | Preserve the researcher's algorithm, generate inspectable code, instrument each operator, isolate changes and run paired trials. Include failures, not just the winning seed. |
| “A technician called in sick. Keep everything already dispatched. I have five seconds.” | Freeze decisions, preview moved visits and disruption, replan, independently verify all commitments and show the actual end-to-end deadline result. |
| “Reproduce this paper.” | Bind paper, dataset versions, preprocessing, assumptions and unresolved ambiguities to each experiment. Separate reported, reproduced and discrepant values. |
| “Hand this optimizer to engineering.” | Export source, locked dependencies, input/output contract, executable CLI or requested library/service, evaluator, regression cases, evidence and a clean-machine replay. No Studio or agent required to run the delivered optimizer. |

### Three tests of the product

A. **Trust:** discover a seeded modeling error even when a benchmark optimum agrees. Show the exact assignment and inequality in the practitioner's terms. Preserve the failing case after the fix.

B. **Performance:** investigate a real family where SolverForge trails a competitor, within an approved budget. Deliver a measured improvement on held-out instances without sacrificing the protected cases. A correct negative investigation is useful, but it does not pass the improvement test.

C. **Invention:** implement a hybrid that uses SolverForge to discover routes, HiGHS to recombine them and SolverForge to improve the result. Compare against both constituents and verify the final plan outside both. A hybrid that loses must be reported as such.

## 2. First complete experience: the extra crate

A planner opens a dispatch project and asks why Van 3 passed. The conversation shows one compact discrepancy table. Clicking its failed row opens the load next to it. Moving between the load, equation and implementation keeps the same run and selection.

![Investigation: conversation and live analysis](visuals/studio-load.webp)

**Use the following numbers, not text baked into the concept art.** Van 2 starts with 98 crates and Van 3 with 99. Each holds 100. Two more crates must be assigned, C-100 (`a`) and C-101 (`b`). Each costs 9 or 6 extra minutes respectively if sent with Van 2. There is no route or time-window model in this tiny example.

- Binary decisions `a2 + a3 = 1`, `b2 + b3 = 1`. Minimize `9 a2 + 6 b2` minutes.
- Remaining capacities: `a2 + b2 ≤ 2`, `a3 + b3 ≤ 1`. The faulty implementation permits two more on Van 3.
- **The trap:** fix C-101 to Van 2. Both versions return the same optimum. A benchmark-only regression passes. Release that pin and evaluate every assignment, including bad ones.

| C-100 | C-101 | Loads V2 / V3 | Trusted model | Faulty version |
|---|---|---|---|---|
| 2 | 2 | 100 / 99 | 15 min | 15 min |
| 2 | 3 | 99 / 100 | 9 min | 9 min |
| 3 | 2 | 99 / 100 | 6 min | 6 min |
| 3 | 3 | 98 / 101 | Infeasible | 0 min |

![Selection follows the row into formulation and code](visuals/studio-model.webp)

A click on `101 > 100` shows `99 + 1 + 1`, highlights both contributors and jumps to the mapped rule. The software must not invent a unique guilty crate. With C-100 locked, C-101 is the only movable one. Without that lock, show both repairs and their costs. **Repairing a plan and correcting a model are different actions.** One creates a child plan; the other produces a reviewed source change and a rerun of affected cases.

![Intervention: preview the transfer before applying](visuals/transfer-preview.webp)

Preview the transfer as an outline at the destination with the original position still visible. The inspector says “Van 3: 101 → 100 · Van 2: 98 → 99 · 6 additional minutes.” Scrub the transition, switch to the exact changed rows, discard, then try it again and apply. A discard leaves the original digest unchanged. Applying creates a child with the pin, cause and validation report. Real routing cases also recompute time windows, downstream arrival, driving rests and stock. Never manufacture these from this LP.

### Run the supplied native case now

From the repository root, after `bash ci/highs.sh`, or point `lib` at another directory containing the matching HiGHS 1.12.0 shared library (32-bit HighsInt):

```sh
lib=$PWD/target/highs/lib
RUSTFLAGS="-L native=$lib" LD_LIBRARY_PATH="$lib" cargo run --locked --release -p studio-capacity-check -- docs/studio/case/load.lp
```

[Model](case/load.lp) · [Rust experiment](case/check.rs) · [observed output](case/observed.txt). The directory is a local source of `libhighs`, not an OR-Tools runtime requirement. This probe uses direct FFI, enumerates decisions independently, changes one bound in memory, checks integrality, objective and bound, and solves the restricted repair. It does **not** run SolverForge, establish a speedup, or validate the renderer. Replace the faulty side with an actual SolverForge model in the first vertical slice; retain this independent control. Do not copy its hardcoded ABI or miniature status handling into production.

## 3. Architecture and ownership

```text
Qt Quick desktop ─ CXX-Qt view models ─ Rust client ── authenticated Hermes gateway
                                           │            conversations, skills, approvals
                                           │                     │
                                    local IPC             project tool adapter
                                           └──────────┬──────────┘
                                           Rust project service
                                 revisions · operations · jobs · evidence
                                      │              │             │
                           SolverForge workers   HiGHS worker   independent judge
                            stock + generated    native C ABI   trusted project tools
```

**One authority for each fact.** The gateway owns sessions, agent policy and model-provider access. The project service owns projects, jobs, runs, experiments and artifact references. SolverForge owns search and its own score. HiGHS owns mathematical results for a particular formulation. The approved independent evaluator decides whether an assignment satisfies the business contract. The UI projects these records. Agent prose never writes a score or approves a change.

### Implementation map — create these paths as their slices begin

| Path | Owns | Must never own |
|---|---|---|
| `apps/studio/` | Rust executable, CXX-Qt QObjects and list models, QML, accessibility, window state, native file dialogs | SQL, solver logic, provider secrets in QML |
| `crates/project/` | Typed IDs, immutable revisions, domain schemas, validation reports, integrity and comparison rules | Qt, network or process launch |
| `crates/service/` | SQLite migrations, artifact store, command dispatch, event journal, queue, worker supervision, budgets | Solver scoring code or model credentials |
| `crates/agent/` | Gateway discovery, transport, resume, capability checks, prompts, tool calls and context attachments | A second LLM loop, portal, provider setup or plugin store |
| `crates/workbench/` | Native behavior port, stock/custom engine request codec, descriptors and dataset editing | Running the old plugin, a second database or web renderer |
| `crates/validation/` | Decision mappings, independent evaluation protocol, differential tests, counterexample reduction | Reusing candidate scoring functions as the judge |
| `workers/highs/` | Safe owned Rust wrapper over pinned `highs-sys`, model inspection, bounds, completion and repair | UI callbacks or shared mutable handles across jobs |
| `workers/solverforge/` | Pinned Workbench Rust host and model integration, generated model execution and hybrid entry points | Reformulating the trusted evaluator behind the practitioner's back |
| `crates/experiments/` | Matrix expansion, common judge, paired statistics, stop rules, study provenance | Scheduling a second set of worker queues |
| `crates/scene/` | Typed scene data, spatial indexing, picking, chart decimation, timeline and geometry transforms | Assigning feasibility from pixels |
| `tests/acceptance/` | Real projects, oracle outputs, parity ledger and end-to-end exercises | Product-only smoke paths that bypass the public commands |

Rust 2024 is the implementation language. Cargo owns the workspace. Use Qt 6 Quick and Quick Controls with a custom theme; CXX-Qt for generated bindings. Keep hand-written C++ limited to Qt APIs unavailable through the bridge, principally a `QQuickRhiItem` renderer. Pass immutable buffers and revision numbers; no per-crate QObject forest, no FFI per search move. Build Qt shaders ahead of time; pin matching Qt SDK, private RHI headers and CXX-Qt in the build matrix. Verify the bridge on all three platforms before multiplying views. Avoid a dependency on Qt Quick 3D. Review redistribution licenses for Qt modules, fonts, map data, HiGHS and every bundled binary before packaging.

Use a per-user service, launched on demand, with an owner-only Unix socket or Windows named pipe and peer checks. No HTTP server required. One writer per project. A solve continues after the desktop closes; shut down idle workers, retain durable state and reconnect by ID. An agent turn can end without cancelling a solve. A service crash marks unrecoverable attempts interrupted; retain the last durable incumbent, make retries new attempts and never charge twice for a duplicate request.

**No Studio Python dependency, interpreter, PyO3, Python adapter or JavaScript application shell.** A practitioner may bring any existing project. Read and annotate its source. With approval, have the existing backend execute its own project commands in its original environment, collect immutable results and compare them. Do not install a toolchain simply to open a project. A remote machine's path is never a local path. Missing toolchain: identify the unavailable operation and host, keep inspection and previous evidence usable.

### Existing code to reuse

- Workbench source [blackopsrepl/hermes-solverforge-workbench](https://github.com/blackopsrepl/hermes-solverforge-workbench), baseline `e8510a26b783d872fb4356065cf25a6ee8b716cb`. The installed plugin checkout was `16d50167a5d7eb850e95921cf748b45ac671d7f7`; the source includes subsequent desktop fixes. Use the source as parity baseline, refresh the delta before release. The running engine reported 0.3.0 and four models. Do not edit the installed plugin.
- Reuse the Rust `engine/host`, `engine/models/*` and `engine/app` via a pinned build from source. Start with the existing one-request stdin / JSON Lines stdout process contract. `engine/host/src/protocol.rs` defines `describe`, `demo`, `solve`, `evaluate`, `view`, `fill`, `roads`, `edits`, `edit`. Do not send Studio metadata to a request that denies unknown fields. Decode structured view data before rendering. If presentation is mixed with markup, expose typed data at the Rust host boundary; never embed the markup. Preserve compatibility for the plugin. Do not duplicate its models or maintain a fork of the search engine.
- `~/dev/solverforge/solverforge` supplies native modeling and scoring; start at `docs/modeling.md` and `docs/constraints.md`. `solverforge new dispatch --shell cli --skip-git` is the generator entry in an isolated empty parent. Inspect the installed generator and host dependency versions before registration; do not assume the sibling checkout is the generated target. `mod.rs` and `lib.rs` contain declarations, re-exports and the planning manifest only. Construction and search use cursors and incremental scoring. Never collect every possible placement eagerly.
- `~/dev/solverforge/solverforge-bench` supplies benchmark methodology and existing cases. Review the CVRP, employee scheduling and job-shop `solver/highs.py` formulations as evidence, not shipped dependencies. Reuse trusted data, judges and published cost conventions under their licenses. No writes to the benchmark warehouse.
- Gateway starting points: `~/hermes-agent/apps/desktop/src/api/canonical-protocol.ts` and `apps/docs/content/en/developer-guide/gateway-{internals,ssh-clients}.md` at inspected checkout `7cb8b8e3282`. Verify the live protocol before implementing. [Gateway contract](https://hermesagent.com/docs/developer-guide/gateway-ssh-clients) · [CXX-Qt](https://kdab.github.io/cxx-qt/book/) · [Qt renderer](https://doc.qt.io/qt-6/qquickrhiitem.html) · [HiGHS C API](https://ergo-code.github.io/HiGHS/dev/interfaces/c_api/) · [Rust bindings](https://docs.rs/highs-sys/).

## 4. Project, agent and evidence contracts

### Durable records

- **Project** = stable ID, name, approved roots, execution location and revision graph. Keep portable sources, input schemas and lockfiles in the project. Keep user-private connection state, job database, credentials and transient builds outside version control. Use SQLite with transactions, foreign keys and schema versions; write blobs by SHA-256 using temporary file, checksum and atomic rename before committing a reference. Recover orphaned writes safely.
- **Revision** = immutable digest of source tree, formulation, mapping, data, evaluator, assumptions and objective policy, with parent IDs and typed changes. Hash actual bytes, including dirty inputs; commit SHA alone is insufficient. Editing an upstream rule makes descendants stale for the new version without rewriting historical verdicts. Show affected experiments before rerunning.
- **Candidate** = instance digest, schema version, stable assignments, ordered lists, explicit unassigned set, pins and units. Do not use row indexes as identities. Separate solver auxiliary variables and geometry from the shared decisions. Preserve original values and normalized values. A field maps to a source span, row/column and implementation rule where available; missing mappings are visible.
- **Run** = revision, engine/build digest, machine, effective settings with origins, seed, threads, budget, start strategy, monotonic trajectory, termination, incumbent, proof scope and validation. Separate queue wait, compilation, model build, search, validation and end-to-end clock. Store raw engine result beside fresh judge scores and timed events.
- **Experiment** = frozen hypothesis, baseline, variants, train/holdout split, matrix, judge, budgets, stopping conditions, metrics and acceptance thresholds. **Finding** = claim, applicable family and scale, preconditions, counterevidence, source run IDs and supersession. Project findings are inspectable independently of agent memory. The repository Nisaba archive stores development decisions, never customer data.

### Command path

For each operation define input, output, stable error codes, permissions, progress events and a native action. Generate the tool schema and Rust client from the same declaration. Run the same command from a button and from an agent and compare persisted effects. Example proposed payload, not a result:

```json
{"v":1,"id":"req-42","project":"dispatch","expected_revision":"r7","op":"preview_move","args":{"run":"run-5","entity":"C-101","destination":"van-2","pins":["C-100"]}}
```

Use an idempotency key scoped to project and actor. Same key and body returns the original receipt; changed body conflicts. Reject stale writes with current revision and diff. `preview` returns an immutable proposed diff, original digest, judge report and expiry. `apply` rechecks revision, parent and digest in one transaction. Invalid drafts stay inspectable; do not promote them to validated solutions. Return `code`, `message`, field paths and recoverable action on error. Keep backend refusals visible.

Persist events as `(job_id, attempt, sequence, monotonic_time, kind, payload_ref)`. Snapshot then replay after cursor; ignore duplicates and refetch gaps. Never discard an incumbent or terminal event when coalescing UI updates. A delayed response may populate history but cannot retarget an active view. Use `queued → running → judging → completed`, plus `invalid`, `failed`, `cancelled`, `interrupted`. Preserve original Workbench status and raw solver termination separately; cancelled with a best plan maps to Workbench incomplete. No incumbent is distinct from infeasibility.

### Hermes integration

1. Offer local discovery and explicitly configured remote connections through authenticated gateway transport, including SSH forwarding and host identity verification. Display backend, profile, execution host and connection state in the status bar. No separate Studio account, bundled provider or dependency on Hermes Desktop. Without a connection, local modeling, native solves, inspection and history still work.
2. Negotiate protocol and permissions. Test real `session.create`, `prompt.submit`, streaming, tool progress, approval, clarification, cancellation and `session.resume` against a compatible backend. Use GUI session semantics. Keep request, input, admission and session IDs distinct. Resolve ambiguous submission outcomes before replay. Do not treat ACP stdio as the native gateway. Store secrets in OS credential storage, never URLs, projects, QML properties, diagnostics or replay bundles.
3. Expose one Rust stdio MCP adapter to the project service. Register it explicitly with Hermes. A project supplies context for relative paths and investigations, never a permission tier. Offer the full SolverForge catalog without per-dataset grants or agent-only solve limits. Hermes alone owns tool enablement, isolation, path policy, revocation and approvals, including Off. Studio reflects only the controls Hermes provides. Do not infer sandboxing from approval mode or add a Studio approval queue. A backend without Studio tools still supports conversation and attachments. Show missing capabilities, never redirect remote work to local compute and keep Studio tools distinct from older plugin records.
4. Persist sessions, drafts, attachments, search, rename, cancellation, reasoning summaries supplied for display, tool results and resumable background tasks. Keep the backend’s skills, memory and model selection available where advertised. Switching profiles must not mix session IDs or permissions. A deleted session cannot delete a project. A dropped connection does not authorize retries of writes.
5. Agent workflow: inspect sources and project findings; state the hypothesis and allowed changes; propose a diff in a separate workspace; show dependency/network costs; build, run and judge; attach evidence to findings; offer accept, revise or discard. The model cannot approve its own patch, change the judge or inspect held-out answers through a tool. Studio enforces shared solver and judge budgets. Hermes alone controls agent execution, permissions, isolation and model and tool budgets. Ordinary studies require no holdout or separate account. Treat reserved cases as exploratory unless independent evaluation is established.
6. Apply the same data-integrity checks to paths for every caller, including symlinks. Hermes owns any additional agent isolation. Treat imported projects, build scripts, macros, model text and tool output as untrusted. Show the actual host, path, command and data leaving the machine. Strip inherited secrets from children. Preserve backend denials. Changing a trusted source, granting a project build, exporting confidential input or deleting data must be auditable. Never use UI approval as a way around backend policy.

## 5. Workbench parity is a release requirement

There is no second Workbench tab. A plugin dataset becomes a project dataset; a plugin solve appears in the same run history as an agent-generated SolverForge build. An experiment started by chat opens the same editable experiment the user could have created. All 37 operations below use the original `solverforge_workbench_` suffixes as stable parity keys. The native implementation must work without the plugin installed.

| Source keys | Native home and required behavior | Negative or boundary test |
|---|---|---|
| `status`, `models`, `model` | Connection and engine status, running count, catalog with summaries, descriptors, levels, demos, latest plans, KPIs and typed parameters. | Wrong executable is rejected; deleted demo never reappears. |
| `model_register`, `model_build`, `model_remove` | Add Project, inspect CLI structure, build asynchronously, stream crate progress and warnings, reveal logs, changed-source detection, rebuild and confirmed removal. | Version mismatch, backend refusal, failed build and missing descriptions visible. Removing records preserves source files. |
| `dataset_create`, `dataset_check`, `datasets`, `dataset` | Demo, inline plan or file; validate without saving; size, tags, issues, plan, parent, last run and searchable lists. | Exactly one source. Check has no DB side effect. Reject oversized files and malformed data. |
| `dataset_update`, `dataset_patch`, `dataset_delete`, `edits`, `changes` | Rename, retag, duplicate, typed model edits and ID-addressed patches, staged grid, parent and from-run replanning, lineage and changes in words. | Reject ambiguous IDs and destructive stale writes. In-place editing only before first use. Confirmation with affected records. |
| `profile_save`, `profile_default`, `profile_delete`, `profile_export`, `profile_import` | Read-only Standard, typed weights, parameters, limits, differences from Standard, default selection, revision-aware saves and JSON round-trip. | Reject unknown rule names, wrong units/types, stale updates and edits to Standard. |
| `solve`, `evaluate`, `run`, `runs`, `run_update`, `cancel` | Evaluate untouched plans; queue prioritized background solves, progress by level, active count, previous run, rename, filters, stop retaining best plan. | Dead worker cannot stay solving. A new point at an unchanged score still advances history. |
| `explain`, `compare` | Constraint and entity matches with implicated IDs, run verdict, profile, KPIs, deltas and two or more plans side-by-side. | Raw weighted scores from different profiles are not comparable; rejudge or refuse. |
| `fill`, `fill_apply` | Select open item, rank scalar assignments or list insertion positions, show level and rule deltas, apply chosen placement to a child. | No implicit first choice. Respect pins and validate stale candidates. |
| `experiment_create`, `experiment`, `experiments`, `experiment_cancel`, `experiment_delete`, `trends` | Dataset × profile × repeat, one judge profile, live cells, comparable ranks, per-series trends with drill-down, cancel and confirm deletion. | Refuse mixed models, over-limit batches and premature completion while judging. |
| `export` | Export exactly one dataset or solved run to a guarded path with round-trip validation. | Refuse missing plan, protected path or conflicting sources. |

### Port the behavior outside those keys too

1. Inventory `schemas.py`, `tools.py`, `commands.py`, `dashboard/plugin_api.py`, `desktop/plugin.js`, `assets/ui/`, `views.py` and `tests/`. Freeze names, arguments, optional defaults, response fields, refusal codes, keyboard actions and fixtures. Translate behavior from `service.py`, `store.py`, `patching.py`, `watch.py`, `worker.py`, `custom.py`, `build_worker.py` and `engine_bin.py` into Rust. Do not ship those files. Preserve equivalent status/install/models/runs commands in the palette, CLI and conversation, verified engine installation, binary override, queue concurrency and change notifications. Compare the pinned source with current upstream before sign-off.
2. Support employee scheduling, task scheduling, pickup/delivery routing and field service routing plus user-defined CLI projects. Exhaust each model descriptor, not just the demo fields. Include shift and contract calendars, skills, time off, working hours, lunch windows, precedence, shared tools, stock consumption/production, pickup order, mode-specific travel, breaks, driving rest and traffic where declared. Test `crew-tasks` and `route-visits` custom fixtures. Respect model-specific restrictions on freezing and placement.
3. Keep effective precedence: model defaults, parent dataset, profile, one-off overrides, dataset settings, later wins. Show the winning source per field. Preserve limits from the snapshot: 200 MiB dataset file, 200 runs per Workbench experiment, 50 profiles per model, integer weights 0–1,000,000. Test the exact boundary and one past it. Inspect the implementation for every other limit. Default parallel setting 0 delegates to the original automatic policy; expose resolved slots.
4. Preserve demos and road behavior. Check hashes for bundled releases and demo networks. Use the engine’s road measurement for new areas, preserve user travel matrices and specific modes. Disclose network bounding boxes and tile requests before access; support offline cached data, proper map attribution and an explicit unavailable state. Never substitute demo roads for user data. Do not mutate the plugin cache.
5. Port every typed editor including nested rows, optional choices, list items, keys named `at`, rows without IDs and inference for undescribed tables. Never let a data column replace row identity. Solver outputs are read-only. Fuzzy matching highlights matched letters, respects all terms and preserves catalog order on empty input. Keyboard activation, breadcrumbs, global run search, model filters, activity chip, chat run cards, replan shortcut and open-beside must work. Resolve legacy run links against the correct imported namespace.
6. Native views include map with numbered stops and route focus, driving time and distance, unplanned list with Fill, day timeline, rosters with open shifts first, resource lanes and time off, assignment boards, live charts, changes, KPI comparisons and trends. Keep the last complete drawing visible while loading the next; label it with its own revision and disable edits until swapped. First paint waits for real geometry. A view refusal shows its reason instead of a blank pane.
7. Import previous work through a read-only consistent SQLite snapshot, including WAL state. Inspect historical migrations in `store.py`; exercise legacy, renamed-table and missing-copy variants on duplicates. Preview counts by kind and dangling references. Preserve source IDs with origin namespace, timestamps, lineage, score points, judges, profiles, builds and warnings. Never launch imported executables. Mark running jobs from another owner external, not newly queued. Resolve duplicate imports by source identity and digest. Verify counts, foreign keys, representative outputs, ignored tombstones and idempotence; roll back the destination transaction on mismatch. Never write into the live plugin database.
8. Create a machine-readable parity ledger with one row per tool, action, field type, view, migration and upstream behavioral test: `source revision | source path/test | Studio command | native route | agent route | fixture | assertion | evidence`. Scan the source to detect missing rows. Translate tests, not HTML snapshots. Check semantic equivalence with frozen inputs and normalized IDs/times. Stochastic solves compare validity, scoring and protocol behavior, not identical schedules. No unexplained omissions, disabled controls or agent-only writes. The plugin stays usable independently.

## 6. Optimization engineering

### Preserve and inspect the original

Start with a folder, a mathematical description, an LP/MPS file, a known solution, a hand-coded heuristic, a paper or a Workbench dataset. Keep original bytes and record generator, data, working directory, environment, arguments, units, objective direction, tolerance and source digest. Support a practitioner-run export as well as approved execution through the connected backend. Expose source, rendered formulation, variable domains, coefficient ranges, sparsity, row bounds, objective offset, hard/soft priorities and known assumptions. Distinguish equations extracted from a file from equations inferred by the agent. Require review of assumptions before claiming validation.

Build a mapping table: `business ID → source variable(s) → domain assignment → SolverForge entity/variable → evaluator rule → source locations`. Show unmapped decisions, auxiliary variables, symmetry, rounding and missing units. For a schedule, the same shift assignment might be a one-hot vector in the trusted formulation and an employee ID in Rust. Translate the assignment in both directions and round-trip it. A name match is not a mapping. A model without a valid mapping can still be inspected and solved; show exactly what cannot be checked.

### SolverForge leads

1. Capture allowed algorithms and frozen choices. Choose scalar variables for ownership and lists for order. Define stable IDs, problem facts, mutable entities, constraints, score levels and explanations. Store a readable rule table and links to the generated code. Do not claim arbitrary Rust closures can be reversed into LP/MPS.
2. Generate an isolated CLI project, implement all placeholders, validate the build, register it and expose it in the same catalog as stock models. Keep score weights and search configuration distinct from business truth. Version and hash compile-time settings with the binary. Verify the binary executing actually contains the intended change.
3. First evaluate fixed assignments without search. Compare every rule contribution and objective component against the trusted judge. Test apply/undo and incremental versus fresh scores on random and adversarial moves. Only then enable construction and local search. Measure time to first feasible, feasibility over time, valid improvement rate, move throughput, rejected moves, phase costs and discrimination by instance size. Label missing telemetry unavailable.
4. Implement practitioner-directed moves, dynamic replanning, decomposition and custom algorithms as source under review. Support external implementations through a versioned file/process contract: read instance and settings; emit candidate, progress, completion or structured failure; validate every imported output. The original implementation remains executable. Avoid rewriting a sound method solely to introduce a new engine.

### HiGHS validates and repairs

Use one pinned native library and matching generated Rust bindings. Build and package the library per target; check ABI width, runtime version and capabilities on start. Put all unsafe calls in a small owned module. One handle per worker job, destroy exactly once, never call Qt from a callback. Check API return codes separately from model status. Use `Highs_readModel`, row/column inspection, options, `Highs_run`, `Highs_getModelStatus`, `Highs_getSolution` and typed info queries. Verify counts, domains, names, sense, constants and representative coefficients after import. Block unsupported or lossy transforms. Inspect LP and MIP first; add supported continuous convex QP with a known analytic case. Never silently relax integers or accept unsupported MIQP as QP.

| Operation | Procedure | Allowed conclusion |
|---|---|---|
| Establish target | Solve the original formulation with recorded seed, threads, tolerances, gap settings and time/node limits. Validate the returned assignment. | Optimum for these inputs within disclosed tolerances if status and proof support it. Otherwise report incumbent and bound separately. |
| Check a plan | Reconstruct the original variables. Check domains and each row. Pin primary decisions on a fresh copy; solve for free auxiliaries if needed. | Existence of a completion for these pins. Optimized auxiliary cost is distinct from the original candidate’s claimed cost. |
| Diagnose | Show residuals, numerical scale and conflicting pins. Request an IIS only when supported and successful; otherwise isolate conflicts through controlled removal and re-solves. | A demonstrated conflict, not a claim that the first conflicting row alone is the cause. |
| Relax | Clone and explicitly relax integrality. Compare a valid bound and fractional decisions with the integer case. | A bound in the appropriate direction, never a feasible integer plan merely because the LP solved. |
| Repair | Lock committed decisions, restrict the free neighborhood, optionally submit a validated start, solve under remaining budget, decode and independently rejudge the whole plan. | Optimal within the restriction at most. A restricted bound is not a global bound. |

Preserve `optimal`, `infeasible`, `unbounded`, `infeasible or unbounded`, time/node/iteration limit, interrupted, numeric failure, bad input and unknown separately. A limit may have a feasible incumbent or none. Check primal status, solution validity, finite values and evaluator before display. Store native bound and gap plus absolute difference in original units. For minimization a valid lower bound cannot exceed a feasible cost beyond tolerance; reverse for maximization. Show no relative percentage when its denominator is effectively zero. Never scalarize lexicographic levels without an approved transformation. Interrupt cooperatively, then terminate only the isolated worker after a grace period; retain validated prior incumbents.

### Independent judge and discrepancy debugger

The judge must not call the optimizer's score function. Prefer the practitioner's existing checker, original model or published validator. If the agent authored the checker too, label it provisional until reviewed against independent examples. Separate implementation agreement, original mathematical feasibility, domain feasibility and quality. A validator error means unknown, not pass.

Use exact integers for counts and money where defined. For continuous residuals record absolute, relative and integrality tolerances with scale; reject NaN, infinity, duplicates, unknown IDs, illegal nulls and missing mandatory decisions. Test each side of a threshold, forbidden pairs, zero capacity, missing assignments, ties, objective sign/offset, time-zone boundaries, travel rounding and pins. Score both solvers' candidates under both mappings, not just each winner in its own system.

For a mismatch, save immutable input, assignment, mapping, versions, first divergent term and severity. Shrink the case by removing unrelated records while preserving the same discrepancy and valid input schema. Label a reduced case as such; claim minimality only if tested. One action saves it as a regression. The agent proposes a change to the candidate, never edits the trusted side to make a test pass. Rerun the reduced case, original case, impacted group and holdout. Show evidence counts and uncovered rules instead of a blanket “equivalent” badge.

## 7. Experiments, invention and delivery

### Overnight investigation

“Investigate why the large cases lose. Eight hours, up to eight cores, no regression on small cases.” Convert that request to an editable contract before execution. Show wall deadline, total CPU allowance, per-job threads, memory and disk caps, solver input files, baseline and competitor versions, datasets, seeds, training split, optional holdout, judge and promotion rules. Calculate the matrix before starting. Never multiply a budget by launching unrestricted children.

1. Replay the baseline. If it cannot be reproduced, resolve input or environment drift first. Track a complete matrix including errors, no-incumbent runs and censored times. Pin equivalent hardware and thread counts; rotate run order. Separate cold-start and warm-start comparisons; allow starts only on comparable terms. Record actual elapsed time, not just the requested limit.
2. Propose a falsifiable hypothesis from evidence. Example: the removal operator destroys feasible large routes. Measure valid moves by phase and rebuild cost; change only the operator, preserve everything else. If that fails, keep the failed variant and why. Include ablations before attributing improvement to interacting changes.
3. Compare feasibility and unassigned work first, then objective at matched budgets and time to the same valid target. Show per-instance paired differences, sample count, spread and paired uncertainty; never average raw objectives across unrelated scales. Plot best valid incumbent as a step function, bounds separately, missing intervals as gaps. Preserve failed attempts in the denominator. A best-known cost is not proof of optimality.
4. Default promotion test for scenario B: predeclare a family with a measured deficit, five paired seeds per instance, equal single-worker budget, identical judge, no lost feasible cases, no worse protected-instance median, strictly better large-family median paired objective and a paired 95% bootstrap interval excluding zero on the held-out improvement. Resample instances, not individual telemetry points. Freeze the candidate before opening the holdout. If evidence is insufficient, report inconclusive. Keep the comparison against the competitor visible even if the change beats the previous build.
5. On quota exhaustion stop admissions, cancel running work within the limit and publish partial coverage. After restart reconcile receipts and actual workers. “What did you learn?” opens a report with hypothesis, matched rows, exceptions, negative results, code diff, budget spent and reproducible commands. Save a finding only with its conditions and linked evidence; supersede rather than rewrite it.

### Hybrid acceptance case

Collect complete feasible routes from SolverForge incumbents over several seeds, preserving customer order, vehicle type, resource occupancy and cost conventions. Deduplicate by semantic signature. For each route `r` introduce binary `y_r`; minimize total selected route cost. Cover each mandatory customer exactly once and enforce fleet/resource availability. Include original feasible incumbent routes to guarantee a fallback when assumptions hold. If vehicle identity matters, index assignments by vehicle and disallow overlap. A customer with no route is a pool defect, not proof the business instance is infeasible.

HiGHS selects a compatible subset. Reconstruct the full plan, re-evaluate cross-route rules and feed a valid solution back to SolverForge. Reject invalid or worse repairs and keep the last valid incumbent. Distinguish pool optimality from global optimality. Record pool generation, master solve, decoding and local improvement time inside the same budget. Run SolverForge alone, the full small-instance formulation where tractable, pool-only and full hybrid; remove each stage in turn. Prove a route from a different incumbent was actually selected and subsequently consumed, rather than reporting a no-op as hybridization.

### Delivery contract

Export selected source, lockfiles, model card, assumptions, mapping, versioned instance/solution schema, chosen profile, termination settings, evaluator, adversarial and regression cases, build recipe, licenses and verification manifest. Offer native CLI, library and service targets; include an application interface when explicitly commissioned for a downstream deliverable. Studio itself stays native. Redact credentials, proprietary data and chats by default. In a clean environment build and run without Studio, compare a known solution and deliberately invalid input, then reimport a fresh result. Distinguish exported, built, validated and deployed; deployment is a separate approved operation.

## 8. Visual and interaction specification

**Quiet conversation, precise instruments.** Borrow the reading comfort of classic Hermes. The identity belongs to Studio. The most striking object should be the data: a truck cut open to reveal its load, a congested shift handover or the point at which a search stopped improving.

- Left rail: Sessions, Projects, Models, Datasets, Profiles, Runs, Experiments and Artifacts, always reachable. Every list is chronological, newest first; project, model and text are filters, never a prerequisite. Several projects stay open at once, each with its own analysis and conversations; switching never discards another project's state. One collapsible sidebar has a project switcher at the top and up to three recent Studio sessions below navigation. Collapsing hides individual rows. Sessions opens a searchable floating switcher with date groups, pins, status and project filtering. Only Studio-created conversations appear, including those without a project. Use the new Desktop client’s chat behavior. Full chat, a draggable resizable non-modal HUD and a minimized status pill share one conversation and draft across navigation. Trends is a view of results. Search and palette target the same destinations. No Studies, Portal, duplicate Experiments, dashboard landing or replica plugin page. Bottom bar: backend and execution host, active jobs and budget. Add a folder once or try the van loading example. A project tracks a formulation and its revisions. Automatic resume is opt-in per project under Settings → Connections; offline work needs no backend.
- Center: selectable prose, real tables, code diffs, properly typeset math, collapsible tool activity, linked result rows and an anchored multiline composer. Preserve drafts and scroll position per session. Do not auto-scroll away from evidence being read. A compact artifact link opens analysis; do not render a second truck in chat.
- Analysis: resizable, detachable, full-focus and closable. Start at roughly 15/33/52 percent on a wide screen. Collapse the rail first; at narrow widths use a stacked split or detached window, never hide the active composer behind the viewport. Save and clamp geometry on restoration, including monitor removal. Thin divider with generous hit target, keyboard adjustment and double-click reset. Closing a pane never cancels a job.
- Default graphite canvas `#141619`, rail `#101215`, surface `#1B1E22`, separators `#30353B`, text `#E9EDF1`, muted `#A6B0BB`, active mint `#71DFBE`, warning amber `#FFBC64`, conflict coral `#FF817D`, comparison blue `#8FB7FF`. Test contrast in the actual render. Pair status with words, shape or pattern. Square structural panels; 5 logical px on controls only. One-pixel separators, 4px spacing scale, no pills, ornamental headings, bevels or nested cards. Meet native window conventions on each OS.
- Faces bundled in the binary and registered natively at startup: Mona Sans 14px UI, 15–16px conversation with generous leading, 12–13px metadata, headings in the same face by weight; JetBrains Mono for source and aligned numbers. An installed family the user selects replaces Mona Sans and persists per user; source stays JetBrains Mono. STIX Two Math only for mathematical expressions. Verify actual resolved fonts, symbols, subscripts, copyable equation text and DPI scaling. Use vector icons with accessible names and tooltips. Native equation layout from a bounded expression tree; unsupported notation stays readable as source.
- Settings: one Settings destination (rail, palette and its own binding) holds every user preference, searchable with the palette's matcher; nothing is configurable only by editing files. Sections: Appearance (interface font, density, reduce motion), Keyboard, Network (road downloads and their grants with revoke, OpenStreetMap use, offline mode), Data (data and road-cache locations with sizes, import from an earlier Workbench, clearing caches), Connections (Hermes backends, tool registration and optional Hermes policy controls; S07) and About (versions, licenses, NOTICE). Settings persist per user, apply immediately, show where a value came from and reset per item, per section or all.
- Solve controls belong to the next run. Choose its profile, time and improvement limits and queue priority there. Manage reusable defaults in the selected model’s Profiles view. Shared queue capacity is automatic.
- Keyboard: every binding is user-configurable, including palette, sidebar, page keys and chords. Changes show conflicts before saving and reset per action or all at once; the palette and tooltips show the user's current bindings. Defaults follow Unix, Hermes and coding-harness conventions (palette Ctrl+P, sidebar Ctrl+S, `/` search, `g` chords), never editor-specific or macOS-only ones; Qt maps Ctrl to ⌘ on macOS.

### Interaction that earns the separate viewport

**One selection, many representations.** Store `(project, revision, run, entity kind, IDs, optional time, optional constraint)` with a navigation history. Select C-101, press Ask, inspect the attached scope, send, then ask for the corresponding inequality. Agent focus requests use typed IDs checked against the current revision. Never interpret arbitrary assistant text as commands. A stale selection opens its historical version or offers an explicit remap. Back restores camera and selection. Hover is transient; pinned selection survives tabs and undocking.

**Scrub a solution, not a movie.** Drag across the convergence plot to the last actual saved candidate at that time. The schedule, map, score and violations change together. Distinguish missing snapshots from flat progress. Pin two instants and show only the assignments that changed. Selecting a degradation highlights the responsible matches and links to that phase's source settings.

**Counterfactual editing.** Drag to propose a move, hold to compare with the baseline, inspect any new conflict and apply only after fresh evaluation. Preview ghost positions and animate only confirmed differences. A late evaluation of an older drag cannot overwrite the latest result. Escape discards. Reduced motion swaps states directly. Keyboard and table actions provide the same operations.

| Surface | Required interaction and truth condition |
|---|---|
| Volumetric load | Translucent shell, instanced crates, fine grid, depth cues, selection outline, orbit/pan/fit, section plane, explode, orientation and isolate. Pick in transformed coordinates. If only capacity is known label **schematic**. Physical packing requires real dimensions, positions, units and orientation; show intersections and bounds only when computed. |
| Transportation | Pan, zoom, isolate vehicle, numbered stops, linked timeline, traffic and unplanned visits. Use actual road geometry or label schematic segments. Synchronize route and load selections. |
| Scheduling and resources | Virtualized Gantt lanes, open tasks, time off, precedence, overlaps, contention histogram, linked roster and zoomable calendar. Show causal contributions, not red decoration. |
| Mathematics and source | Expand indexed equations to concrete rows, sparse matrix zoom, coefficient and residual inspector, mapped source on either side, assumption diff, reveal a counterexample and save it. |
| Experiments | Brush trajectory, time-to-target, distributions, paired deltas, per-seed drill-down and nondominated frontier. Label observed Pareto points, not a proven frontier. Clicking a point opens its exact plan. |

Batch drawing via Qt scene graph and native RHI buffers. Keep picking and drawing on the same transform; use CPU-side spatial lookup and a selectable table for accessibility. Bound scene caches, upload only changed ranges and decimate display curves without dropping extrema or raw evidence. If accelerated rendering fails, retain interactive projected geometry, linked picking and all scientific operations with a visible renderer diagnosis. A static image is never a fallback for analysis.

Provisional acceptance budgets, not measurements: at 1440×900 with 1,000 crates or 10,000 scheduled items, measure p95 frame time ≤33 ms during manipulation, p95 selection feedback ≤100 ms, and no UI-thread solve or blocking disk operation. Record hardware, driver, scale and trace. Test at 1280×800, 1920×1080, 100/150/200% scaling, keyboard-only input, reduced motion and long labels. Review temporal transitions, not only stills.

## 9. Ordered implementation queue

Start at S00. Each slice depends on its predecessor. Deliver working vertical behavior before expanding the next subsystem. Keep one active branch and one writer. For each row: record a failing public scenario, implement it, test the negative path, run the real artifact, examine the UI in Lumen when present, attach evidence to the exact revision and only then advance. A failed gate stays open. Do not ask for routine design approval between rows. Do not publish, tag, change upstream repos or spend unapproved compute.

| ID | Implement in order | Exit evidence required |
|---|---|---|
| S00 | Read Nisaba, this plan, current Git status and pinned source. Reproduce the supplied case. Generate the Workbench parity ledger and dependency/license inventory. | Exact four-row result; a changed capacity fails the fixture; 37 tool keys plus non-tool behavior and tests enumerated. |
| S01 | Build the Rust/CXX-Qt application, QML theme, two-pane shell, service handshake, project creation, durable revisions and event replay. Establish real local and remote gateway compatibility with one session before scaling. | Launch on three OSes. Type and resume a real turn, deny an action, disconnect and reopen a project offline. Prove no duplicate prompt or wrong-host fallback. |
| S02 | Add the SolverForge dispatch model, native HiGHS worker, independent count judge and exact decision mapping. Evaluate all four assignments before enabling search. | Seed the fault in the candidate only. Detect one false acceptance; a corrected build agrees on all four. Confirm equal-optimum control and failed pinned plan. |
| S03 | Ship the first polished load, formulation and source views with selection, preview, child apply, discard and regression capture. | Reproduce section 2 through chat and direct controls. Verify screen, selection IDs, stored parent and child hashes, restart and stale preview rejection. |
| S04 | Integrate the pinned Rust Workbench host and all four stock models. Port installation, discovery, queue, evaluate, solve, progress, cancellation, history, explanation and comparison. | For each stock model execute describe → demo → evaluate → solve → explain → export. Kill a worker, cancel a solve and reopen after client exit. |
| S05 | Port dataset editor, lineage, profiles, typed settings, custom registration, build workers, access guards and import migration. | Run both custom fixtures, invalid builds and version mismatch. Exercise nested edits, settings precedence, stale writes and repeated snapshot import. |
| S06 | Implement native road views, Gantt, boards, model edits, Fill, replanning, freezes, transitions, status links, fuzzy search, keyboard parity and the Settings destination with user-configurable bindings. | Replan a real disruption with committed assignments unchanged. Confirm route geometry, open items, time off, no blank redraw, fill rankings and child lineage. Rebind an action, see a conflict refused, reset it, and find every setting kept after a restart. |
| S07 | Complete all agent operations, Hermes-owned optional controls, skill and attachment support, remote workspace handling and project-independent session lifecycle. | From a separate backend start a solve and pick up the same run directly in Studio. Verify Hermes refusal and disablement through the client. With approvals off, no Studio permission prompt or agent-only restriction intervenes. Verify identical revision, data and result checks on both routes. |
| S08 | Complete Workbench experiments, judge queue, trends and score history. Reconcile every parity row including command, dashboard and desktop-only behavior. | Mixed-model and oversize rejection, awaiting-judge status, identical comparison semantics, cancellation, confirmed delete, zero unexplained ledger gaps with plugin absent. |
| S09 | Extend source ingestion, mathematical review, LP/MPS, convex QP, completion, relaxations, numerical diagnostics, independent checkers, minimization of failing examples and impact tracking. | Reproduce an external practitioner project through its own tools. Exercise minimization, maximization, infeasible, unbounded, timeout with/without incumbent, auxiliaries, unsupported input and objective drift. |
| S10 | Implement algorithm authoring, controlled experiments, budget enforcement, protected holdouts, evidence memory, trajectory replay, frontier and report export. | Complete scenario B with a real benchmark and reproduce an unsuccessful trial. Verify restart, budget cutoff and no selection using the holdout. |
| S11 | Implement restricted repairs and the route pool master, reinjection and ablations. | Pass scenario C. Show actual mixed routes and independent validation, and reject a restricted optimum presented as a global one. |
| S12 | Package optimizers and Studio; harden migration, recovery, accessibility, CPU/GPU behavior and signing. Re-audit Workbench drift. | Pass section 10 on installed artifacts, replay exported solver on a clean host and verify csemver surfaces in an independent rehearsal. |

### Linux development loop for every UI slice

Create `--data-dir` and `--project` as real launcher options in S01. The following is the target procedure **after** the binary exists. Set `app` to its absolute built path and `project` to an isolated copy. Never drive the user's active project. Use the same named Lumen session through review. Never use a private compositor.

```sh
lumen-cli status
lumen-cli ensure studio-dev "$app --data-dir $TMPDIR/studio-review --project $project" --owner studio
lumen-cli accessibility studio-dev
lumen-cli tree studio-dev --all
lumen-cli frame studio-dev "$TMPDIR/studio-before.png"
# Set x and y from the current visible control's frame bounds, not a concept image.
lumen-cli click studio-dev "$x" "$y"
lumen-cli type studio-dev 'Show the capacity constraint for C-101'
lumen-cli tree studio-dev
lumen-cli frame studio-dev "$TMPDIR/studio-after.png"
lumen-cli feedback studio-dev
```

Inspect both frames. Check accessible name, clipping, overflow, focus, font resolution, viewport state and the actual project result. Use native Qt interaction tests for gestures and fine-grained keyboard cases missing from the CLI. Read annotations between iterations; after fixing and rechecking an item use `lumen-cli ack studio-dev --id "$id"`. Copy evidence out of scratch. Verify the running build ID after rebuilding; stop and ensure the same name if the old process remains. Stop only the owned session after review. Windows and macOS require independent native tests, not a Linux screenshot.

### Repository and release discipline

At session start run `nisaba --quiet docs/agents/drift-guard.nisaba scan drift-guard/`. Record durable project decisions with source and witness, use `--supersedes` for changed decisions, checkpoint and verify. Track the archive, not the rebuilt index. Never put secrets, chat transcripts or transient job progress in it.

The initial workspace owns the capacity probe only. Add members when they have real code. Inherit `[workspace.package]` version and add one name-anchored `Cargo.lock` updater per member to `csemver.toml` in the same change. Derive About, installer and binary versions from Cargo metadata. Use Conventional Commits; keep the installed pre-commit hooks and extend them for Rust, QML and bridge checks with the first application build. Add `make check`, `make acceptance` and `make package` in S01 as real entry points, not placeholders. The first runs formatting, Clippy with warnings denied, locked tests, QML lint, native tests and parity/schema checks; the second runs the real installed flows; the third builds per-platform bundles. Until then use the explicit probe command above, `cargo fmt --all -- --check` and `cargo clippy --locked --all-targets -- -D warnings`.

Before a release, run `csemver --dry-run` on a clean committed candidate, rehearse a real bump in an independent disposable clone, inspect tag target, changelog, manifest, every lock entry and packaged About version. Never rehearse tags in a linked worktree. Release only on explicit authorization, one coherent iteration per tag, and gate the exact shipped revision.

## 10. Final examination

Use a clean user profile on Linux, Windows and macOS. Deliver a Linux installable bundle, signed Windows installer and signed/notarized macOS app with Qt platform plugins, renderer assets, fonts, native HiGHS, SolverForge workers, notices and checksums. No browser shell, no mandatory external agent setup to open data, no development checkout on PATH. Document optional project toolchains separately. Verify update and rollback using a copied database; preserve the user's original files on failed migration.

- [ ] A practitioner brings a trusted project in their existing environment. They can inspect the original, run it, test another assignment and correct the candidate without reading Rust. Both a complete mapping and an honest partial mapping are demonstrated.
- [ ] Scenario A fails with a seeded error and passes after correction. The initial benchmark alone would have missed it. The original source and judge hashes do not change.
- [ ] Every Workbench capability is available natively, through the agent where applicable, and in one coherent project history. The upstream delta and parity ledger are clean. The previous plugin is not required.
- [ ] Real local and remote backends work. Kill the client, detach analysis, switch profiles, drop a connection, decline a tool and reopen. No lost work, duplicated mutations or silent host changes.
- [ ] Scenario B has independently evaluated quality and time evidence, including protected cases and losses. Scenario C proves both engines contributed to the same solution and documents the scope of each bound.
- [ ] Each scientific surface supports selection, keyboard access, direct changes where meaningful and a link back to its source. The UI performance traces, error states and Lumen review are attached alongside native Windows and macOS results.
- [ ] A different engineer can rebuild the exported optimizer, reject an invalid plan and reproduce a valid result without Studio, the original conversation or a model-provider account.

Keep one evidence directory per revision and case: inputs and hashes, tool versions, commands, exit codes, raw events, independent verdicts, comparison table, before/after frames, tree dumps and unresolved failures. A screenshot cannot certify an objective. A solver status cannot certify a business rule. The decisive demonstration is a practitioner finding where the software disagreed with their mathematics, correcting it, and taking a working optimizer away.
