# WIREFRAME — SolverForge Studio public API map

The canonical map of every public item in the workspace. Check here before using
or changing a public item; if you change one, change this file in the same commit.

Reading order follows the dependency direction: `project` defines identity,
`service` persists it, `validation` and the workers judge and solve it, `agent`
connects it to a Hermes gateway, `apps/studio` presents it.

## crates/project — identity, revisions, candidates

Typed IDs (`id.rs`), immutable revisions (`revision.rs`), and the candidate
contract (`candidate.rs`). No solver, no I/O beyond hashing.

| Item | Kind | Notes |
|---|---|---|
| `IdKind`, `IdKindLabel` | trait | Marker + prefix label; `define_id!` mints the concrete types |
| `ProjectId`, `RevisionId`, `CandidateId`, `JobId`, `RunId`, `RequestId` | struct | Random 128-bit, prefixed (`prj-`, `rev-`, `req-`, …). `RequestId::generate()` per command |
| `Change` | enum | What a revision changed (`Formulation`, …) |
| `Part` | struct + `bytes` / `file` | One named byte blob of a revision (file name → content) |
| `RevisionDigest` | struct + `compute(&[Part])` | SHA-256 over the sorted parts; content-addresses a revision |
| `Revision` | struct + `root` / `child` / `descends_from` | Immutable node: digest, parents, changes, timestamp |
| `RevisionGraph` | struct + `add` / `get` / `head` / `stale_after` | In-memory graph; `stale_after` lists descendants of a superseded revision |
| `DecisionId(pub String)` | struct | Business identity ("C-101"); never a row index |
| `Assignment` | struct | `original` + `normalized` JSON values and the `unit` ("vehicle_id") |
| `Candidate` | struct | `schema_version`, `instance_digest`, ordered maps of `assignments`/`ordered`/`unassigned`/`pins` |
| `Candidate::signature` | method | SHA-256 over the serialized candidate. Pins and instance digest are part of identity |
| `MappingEntry`, `SourceSpan` | struct | Business ID → source variables, spans (file + line range); missing mappings stay visible |
| `Verdict` | enum | `Pass` / `Fail` / `Unknown`; a validator error maps to `Unknown`, never `Pass` |
| `ValidationReport` | struct | Three layers: `implementation_agreement`, `original_feasibility`, `domain_feasibility`, plus `violations` |
| `Violation` | struct | Constraint in the practitioner's terms, `implicated` IDs (plural when several) |
| `Severity` | enum | `Error` / `Warning` |

## crates/service — the project service

Persistence and transport. Owned by the per-user service process; the desktop
talks to it over IPC only.

### store / artifact / journal

| Item | Kind | Notes |
|---|---|---|
| `store::open(path)` | fn | Opens/creates `service.db`, WAL, `synchronous=FULL`, applies pending migrations |
| `store::SCHEMA_VERSION` / `migrations()` | const / fn | Schema v23; migrations apply once inside one transaction |
| `ArtifactStore::open(root)` / `put(&[u8])` | fn / method | Content-addressed files under `<data>/artifacts/<sha256>`; `put` re-verifies existing files before returning |
| `ArtifactStore::get(sha)` / `get_verified(sha)` | method | `get_verified` re-hashes and returns `None` on mismatch |
| `journal::Journal::new(&Connection)` / `append(...)` / `read_since(cursor, max)` | struct | Per-job event sequences `(job, attempt)`; replay starts at sequence 1 |

### dispatch — commands and state

| Item | Kind | Notes |
|---|---|---|
| `Command` | struct | Envelope `{v, id, project, expected_revision, op, args, actor}` |
| `Service::open(data_dir)` | fn | DB + artifact store + graphs; panics never, errors as `ServiceError` |
| `Service::dispatch(&Command)` | method | One op per command; wraps each write in one transaction |
| `ServiceError` | struct + `new(code, message)` / `to_json` | Stable string codes (`stale_preview`, `invalid_argument`, `denied`, …) |

Operations (dispatched by `op`, reads answer current state, never a stored receipt):

| Op | Write? | Purpose |
|---|---|---|
| `service.handshake` | no | Identity: `BUILD` digest from `build.rs` source hashing |
| `service.shutdown` | — | Exclusive-lock, ack, exit; used by the desktop's upgrade path |
| `project.create` / `project.open` | yes | Register a data dir / ingest files into a root revision |
| `project.list` | no | Known projects |
| `revision.commit` / `artifact.put` | yes / yes | Durable revision chain over content-addressed parts |
| `artifact.list` / `artifact.get` | no | Filter by digest, page newest first, verify the bytes before returning them. `preview: true` requests a text excerpt with byte count and truncation flag. |
| `workbench.status` / `workbench.models` / `workbench.model` | no | Engine capacity and CLI target, catalog and details. `list: "datasets"` or `list: "profiles"` includes a chronological cross-model index without loading each plan. |
| `workbench.model_register` / `workbench.model_build` / `workbench.model_remove` | yes / no / yes | Register an existing CLI project, inspect Cargo progress, or remove the built adapter and its data. The source folder belongs to the practitioner. |
| `workbench.datasets` / `workbench.dataset_table` / `workbench.settings` | no | Dataset search, editable fields and the effective settings for the next run |
| `workbench.solve` / `workbench.evaluate` | yes | Start a search or evaluate the assignment as supplied |
| `workbench.runs` / `workbench.run` / `workbench.view` | no | Run history, score trajectory and plan drawing. A `snapshot_ms` lookup identifies a saved plan within that run. |
| `workbench.fill` / `workbench.fill_apply` | no / yes | Rank possible placements, then apply one to a child dataset |
| `workbench.experiments` / `workbench.experiment` | no | Experiment catalog, individual results and progress |
| `conversation.current` / `reserve` / `bind` | no / yes / yes | Gateway session ↔ project association, reservation precedes session creation |
| `events.replay` | no | Journal replay from `(attempt, cursor)` |
| `dispatch.inspect` / `dispatch.current` | yes / no | Run the `studio-dispatch` worker on the exact stored formulation; cached dossier per revision |
| `dispatch.capture` | yes | Store the counterexample as a regression artifact |
| `dispatch.focus` / `dispatch.import` | no / yes | Select a mapped business ID in the dossier; import an assignment as the checked plan |
| `preview_move` | yes | Restricted repair bound to actor + revision + parent digest + expiry; returns a proposal id + digest |
| `apply` / `discard` | yes | Consume a proposal; apply moves to a child plan, discard keeps the parent digest unchanged |
| `formulation.review` / `save_candidate` / `capture` / `replay` / `compare` / `current` / `source` | yes / yes / yes / no / no / no / no | Inspect a formulation against its mapping, save a candidate, store a regression, replay a stored report, compare two plans, read the active dossier or the exact source snapshot |
| `study.plan` / `select` / `sources` / `preview` / `freeze` / `run` / `trial` / `cancel` / `evaluate` / `compare` / `findings` / `save_finding` / `export` | mostly yes | The old routing-benchmark comparison (see `study*` below). `study.evaluate` and `study.run` execute; the rest read, save or seal |
| `workbench.edits` / `changes` / `dataset_check` / `dataset_delete` | yes | Editable fields, lineage, check-without-saving, deletion with token |
| `workbench.move_preview` / `move_apply` | yes | Proposal and child application for any dataset, same receipt shape as `preview_move` |
| `workbench.variant_source` / `variant_create` | yes | Read and branch a registered model's source without touching the practitioner's checkout |
| `workbench.optimizer_preview` / `export` / `export_optimizer` / `export_dispatch` | yes / yes / yes / yes | Preview and write the self-contained source handoff |
| `workbench.model_preview` | no | Dry-run of a registration |
| `workbench.import` / `import_preview` | yes / no | Import a previous plugin database through a read-only snapshot |
| `workbench.watch` | no | Per-desktop cursor: polling one window never consumes another's events |
| `workbench.cancel` / `run_update` | yes / yes | Stop a run keeping its best plan; rename a run |
| `workbench.roads` / `roads_allow` / `tile` | mixed | Road status/measure/download grant and one visible map tile per request |
| `workbench.trends` | no | Finished-solve score history for one model |
| `settings.get` / `settings.set` / `settings.reset` / `settings.road_revoke` / `settings.roads_clear` | no / yes / yes / yes / yes | Network preferences, road grants, parallel-solve slots, local cache management |

### workbench modules — the model engine surface

| Module | Purpose |
|---|---|
| `workbench.rs` (`Queue`, `engine_path`) | The engine (`workers/workbench/engine`, pinned at `e8510a2`): process launch, run queue with parallel slots, solve/evaluate/view plumbing |
| `custom.rs` | Custom models: register a solverforge-cli project, build it into `custom/<model>/<build>/`, record identity, never replace a build |
| `datasets.rs` | Datasets from a demo, an inline plan or a `.lp`; lineage; one source of truth per dataset |
| `profiles.rs` / `settings.rs` | Settings profiles (read-only Standard per model) and effective run settings with precedence |
| `experiments.rs` | Experiments: model × datasets × profiles × repeats; the pinned host alone evaluates candidate plans |
| `ranking.rs` | Order host-reported results; no plan evaluation here |
| `insight.rs` | A plan drawn for people; what a replan changed (`view`, `compare`) |
| `geometry.rs` | The pinned host flattens failed legs into endpoint pairs; this recovers the actual road spans and gaps per route |
| `tables.rs` / `patching.rs` / `projection.rs` | The dataset editor's reading of a plan; JSON Patch by record id; execute a complete one-hot assignment against a CLI model |
| `guards.rs` | Path guards: JSON only, canonicalized, no hidden directories; same rules for every caller |
| `import.rs` | Import a previous plugin database through a read-only snapshot; idempotent, rolls back on mismatch |
| `handoff.rs` / `handoff/variant.rs` | Export the pinned stock workspace or a model's reviewed inputs; branch a registered model into a variant folder with before/after hashes |
| `optimizer.rs` | Self-contained source handoff for the built-in dispatch case (`export_dispatch`) |
| `streets.rs` / `tiles.rs` / `release.rs` | Cached cartography; one visible OpenStreetMap tile per request; explicit per-user engine installation, never a download on discovery |
| `trends.rs` / `watch.rs` / `preferences.rs` | Score history; per-desktop cursors; network preferences and local cache management |
| `trial*` / `dispatch/study_job.rs` | Serial Linux investigation worker: budget (`TrialBudget`, `Attempt`), journal reservations, ordinal matrix, pinned judge outside the solver unit, staging and disk reservations, address-space limits, seccomp via `systemd-run --user` |
| `dispatch/investigation.rs` | Proposals bound to actor + revision + plan digest; the capacity recount from the mapping and its reduction; the study commands |
| `mcp.rs` / `mcp_catalog.json` | One stdio MCP adapter exposing the catalog to Hermes (`serve`, `operation`); `studio-service --data-dir DIR --mcp PROJECT` |
| `process.rs` | `background(program)`: launch a long-lived child with a cleared environment |

### ipc / server / client

| Item | Kind | Notes |
|---|---|---|
| `ipc::{Listener, Stream, bind, connect, exists, peer_is_owner, set_timeouts}` | module | One shape, two transports: owner-only Unix socket; Windows named pipe with a current-user DACL and `PIPE_REJECT_REMOTE_CLIENTS` |
| `server::bind(endpoint)` | fn | Refuses an endpoint another process owns |
| `server::serve(listener, service)` | fn | Accept loop; per-command locking; idle connections closed; `peer_denied` for foreign peers |
| `server::BUILD` / `probe` / `probe_error` | const / fn | Build identity + one-shot handshake probe with the failure reason |
| `client::open_project(data, path)` | fn | Writes the dispatch example when `path` is `None`, opens, verifies replay (first event sequence 1, digest = revision digest) |
| `client::ensure_service(data)` | fn | Endpoint path, probe-and-upgrade loop (40 ms ticks, 3 s deadline); spawns the sibling binary with a cleared environment |
| `client::request(data, op, project, args)` / `call(socket, command)` | fn | One command per fresh `RequestId`, actor `"ui"` |

## crates/validation — the independent judge

| Item | Kind | Notes |
|---|---|---|
| `Instance` / `Van` / `Instance::load_case()` | struct | The business contract as facts: start loads, capacities, crates |
| `judge(&Instance, &Candidate)` | fn | Recounts every van; knows nothing about HiGHS or SolverForge. Names every implicated crate when a van is over |
| `dispatch_mapping()` | fn | `MappingEntry`s for `docs/studio/case/load.lp`: business ID → LP variables → rows → evaluator rule, with source spans |
| bin `studio-dispatch` | process | The real inspection worker: verifies it got the exact trusted LP, runs HiGHS on the original and both restricted repairs, scores all four assignments with SolverForge, refuses a seeded build, prints one JSON dossier |
| feature `seed-capacity-fault` | cargo | The one-crate modeling error, candidate side only; default builds are correct |

## workers/highs — pinned HiGHS

| Item | Kind | Notes |
|---|---|---|
| `HighsJob::new()` | fn | Owned handle; verifies runtime version (1.12.0) and 32-bit `HighsInt`; silences solver output |
| `read_model(&Path)` | method | LP/MPS in; returns column count |
| `col_index` / `row_index` / `col_is_integral` | method | Name lookups are model errors, not panics |
| `change_col_bounds` / `change_row_bounds` / `pin_col` / `set_row_upper` | method | Bounds and repair; API return codes checked separately from model status |
| `set_int_option` / `set_double_option` | method | Passthrough options (threads, gaps, time limit) |
| `run()` | method | Classifies every native model status into `Outcome`; refuses non-finite solutions; never promotes an empty buffer to an incumbent |
| `Outcome` | enum | `Optimal {objective, bound, values}` (MIP bound required when the model is integral), `Infeasible`, `Unbounded`, `InfeasibleOrUnbounded`, `Limit {native_status, incumbent, bound}`, `Interrupted`, `NumericFailure`, `Unknown` |
| `HighsError` | enum | `Api {op, code}` / `Model(String)` / `InvalidUtf8` |

Linking: `highs-sys` 1.12.1, `discover` feature, against the pkg-config file at
`target/highs/lib/pkgconfig/highs.pc` (`bash ci/highs.sh` builds it).

## workers/solverforge/dispatch — the generated model

CLI-generated (`solverforge new dispatch --shell cli`). Managed
`@solverforge:begin/end` blocks are generator-owned; never rewrite them by hand.

| Item | Kind | Notes |
|---|---|---|
| `domain::{Van, CrateItem, Plan}` | struct | `Van` is a fact (start load, capacity, slot); `CrateItem` is the planning entity (`van_idx` scalar variable, `pinned` via `#[planning_pin]`) |
| `constraints::create_constraints()` | fn | `dispatch_minutes` (soft: extra minutes on Van 2) and `van_capacity` (hard: projected join + grouped collector over van facts) |
| `data::{DemoData, generate}` | enum / fn | Fixed fixture matching the trusted LP: Van 2 at 98, Van 3 at 99, C-100/C-101 |
| `assignment::fixed_plan(&[(&str,&str)])` | fn | Business IDs → planning variable; rejects unknown, duplicate and missing decisions before the engine sees them |
| `assignment::evaluate(&[(&str,&str)])` | fn | `solverforge::analyze` on the fixed plan; the scoring entry point for differential tests |
| `solver::SolverService` | struct | Thin retained-job wrapper over `SolverManager`: `start_job` / `subscribe` / `pause` / `resume` / `cancel` / `delete` / `get_snapshot` / `analyze_snapshot`; `solve_once(plan)` drives a job to its terminal event |
| `api::{PlanDto, TelemetryDto}` | struct | CLI/JSON surface (`dispatch demo-data`, `dispatch solve`, `dispatch evaluate`) |
| tests/benchmark.rs | test | Runs the real binary: pinned optimum agrees, unpinned run exposes the seeded error |

## crates/agent — the Hermes gateway link

| Item | Kind | Notes |
|---|---|---|
| `attach::locate_hermes(explicit)` / `attach(&Path)` | fn | Finds a local Hermes install and reads its gateway endpoint |
| `Attach` / `Endpoint` | struct | Resolved socket/HTTP endpoint for the gateway |
| `connection::Connection` | struct | One authenticated WebSocket to the gateway, JSON-RPC 2.0 frames; `loopback_authority` currently restricts addresses to `127.0.0.1`, `::1`, `localhost` |
| `protocol` | module | Client half of the canonical session wire (`hermes-gateway-v1`) |
| `gateway::Gateway` | struct | Session operations over one connection: connect, capabilities, create/resume/submit/approvals/interrupt/close |
| `ssh` (removed in #5) | module | OpenSSH forwards one loopback WebSocket; OpenSSH owns authentication and known hosts |
| `secret` | module | The WebSocket ticket is the connection's only credential; OS credential storage, never logged |
| `fake` | module | A scripted fake Hermes gateway for tests and the desktop dev loop |
| `error::AgentError` | enum + `code()` | Stable codes for the UI; messages never include secrets |

## apps/studio — the desktop shell (CXX-Qt)

Rust side; QML consumes the observed properties through the generated
`ai.solverforge.studio` module.

| Item | Kind | Notes |
|---|---|---|
| `bridge::AppController` | QObject | Properties: backend/session state, project identity and revision, `dispatch_case`, `inspecting`, `investigation` JSON. Invokables: `initialize`, `open_project`, `try_dispatch`, `investigate(op, args)`, `choose_font` |
| `bridge::investigate` | method | One service round trip off the GUI thread; generation-checked result delivery; ops limited to the dispatch set |
| `bridge::launcher_options` | fn | `--data-dir` / `--project` handling, Windows `LOCALAPPDATA` fallback |
| `conversation::ConversationRust` | QObject | `QAbstractListModel` over gateway events: `connect_backend`, `send`, `respond` (approval choices), `disconnect_backend` |
| `fonts::install(data_dir)` / `choose` / `families` / `saved_family` | fn | Bundled Mona Sans + JetBrains Mono registered before QML load; a user-chosen installed family replaces the interface face |
| `cpp/native.{h,cpp}` | C++ | The necessary native bridge only (window icon, taskbar identity) |

`Main.qml` owns navigation. The sidebar, `CommandPalette.qml` and keyboard
bindings open the same destinations. `WorkbenchView.qml` requests indexes and
opens a specific model, dataset, profile or run. `AppController::workbench`
returns tagged replies off the GUI thread. `RecordHistory.qml` owns the
experiment and artifact lists. `SettingsView.qml` owns user preferences.
`StudyEditor.qml` and `StudyEvidence.qml` present the routing-benchmark
comparison. `VariantEditor.qml` edits and reviews a model variant;
`RegisterPopup.qml` registers and builds one.

`PlanInspector.qml` follows solver updates, holds a drawing for inspection and
replays saved snapshots. `PlanDrawing.qml`, `RouteDrawing.qml` and
`SearchTrace.qml` present the plan and its history. `StreetTiles.qml` fetches
the visible map tiles. `DispatchView.qml` links
load transfers to source rows. `FormulationView.qml` connects source snapshots,
`CoefficientMatrix.qml`, `CandidateCheck.qml` and `CapacityVolume.qml`.
`Theme.qml` provides the shared typography, spacing and colors.

## Process contracts

- **Desktop ↔ service**: one JSON command per line over the per-user endpoint;
  upgrade by `BUILD` comparison; replay verified after open.
- **Service ↔ worker**: the service snapshots the exact stored formulation to a
  temp file, spawns `studio-dispatch` (`STUDIO_DISPATCH_WORKER` overrides the
  path for tests), clears the environment, enforces a 3-second wall clock, and
  rejects output whose `seeded` flag is true or whose echoed source differs.
- **CLI (dispatch crate)**: `dispatch evaluate --c100 <van> --c101 <van>`,
  `dispatch solve [--pin-c101]`, `dispatch demo-data [--size standard]`.
