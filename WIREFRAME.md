# WIREFRAME — SolverForge Studio public API map

The canonical map of every public item in the workspace. Check here before using
or changing a public item; if you change one, change this file in the same commit.

Reading order follows the dependency direction: `project` defines identity,
`service` persists it, `validation` and the workers judge and solve it, `agent`
connects it to a Hermes gateway or local Pi, `apps/studio` presents it.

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
| `project.create` / `project.open` / `project.open_folder` | yes | Register a data dir / ingest files / snapshot a folder into a root revision |
| `project.list` / `directory.select` | no / yes | Known directories / validate and remember a working path without ingesting files |
| `problem.list` / `problem.get` / `problem.targets` / `problem.activity` | no | Names, versioned definition, owned and used resources with counts, and the Problem's work newest first |
| `problem.create` / `problem.update` / `problem.delete` | yes | Named identity, append definition against `problem_revision`, archive without deleting evidence |
| `problem.link` / `problem.unlink` | yes | Use or stop using a shared model, dataset or session. Owned kinds are refused with `owned` |
| `problem.file` | yes | Give an unfiled run or experiment its one owner; an experiment brings its runs |
| `problem.prefer` | yes | Pin one version of a model's profile for this Problem; omit `profile` to use the model default |
| `formulation.list` / `formulation.versions` / `formulation.link` | no / no / yes | Index snapshot files by directory ID and filename / distinct contents by stored digest / give the file its one owner |
| `revision.commit` / `artifact.put` | yes / yes | Durable revision chain over content-addressed parts |
| `artifact.list` / `artifact.get` | no | Filter by digest, page newest first, verify the bytes before returning them. `preview: true` requests a text excerpt with byte count and truncation flag. |
| `workbench.status` / `workbench.models` / `workbench.model` | no | Engine capacity and CLI target, catalog and details. `list: "datasets"` or `list: "profiles"` includes a chronological cross-model index without loading each plan. |
| `workbench.model_register` / `workbench.model_build` / `workbench.model_remove` | yes / no / yes | Register an existing CLI project, inspect Cargo progress, or remove the built adapter and its data. The source folder belongs to the practitioner. |
| `workbench.datasets` / `workbench.dataset_table` / `workbench.settings` | no | Dataset search, editable fields and the effective settings for the next run |
| `workbench.solve` / `workbench.evaluate` | yes | Start a search or evaluate the assignment as supplied |
| `workbench.drafts` / `workbench.compatible` | no | Runs being put together, each with its preview, what differs from its source run and what blocks it; what fits a chosen dataset or model |
| `workbench.draft_save` / `workbench.draft_delete` | yes | Start, change or discard a draft run |
| `workbench.draft_submit` | yes | Turn a draft into the run its preview showed |
| `workbench.runs` / `workbench.run` / `workbench.view` | no | Run history, score trajectory and plan drawing. A `snapshot_ms` lookup identifies a saved plan within that run. A view downloads missing roads unless `local_only` is set; the tables set it and answer `roads_required` with a notice instead. |
| `workbench.fill` / `workbench.fill_apply` | no / yes | Rank possible placements, then apply one to a child dataset that records the names shown |
| `workbench.experiments` / `workbench.experiment` | no | Experiment catalog, individual results and progress |
| `project.context` / `project.rename` | no / yes | Current directory snapshot; change the display name |
| `conversation.current` / `conversation.list` | no | Active association and saved sessions |
| `conversation.reserve` / `conversation.bind` / `conversation.title` | yes | Reserve before session creation, bind the gateway ID, update the title |
| `events.replay` | no | Journal replay from `(attempt, cursor)` |
| `check.inspect` / `check.current` | yes / no | Inspect the stored formulation; read the cached dossier |
| `check.capture` / `check.focus` / `check.import` | yes | Save a regression, select a mapped ID, import an assignment |
| `check.preview` / `check.apply` / `check.discard` | yes | Reserve a revision-bound repair, create a child plan or discard the proposal |
| `formulation.review` / `formulation.save_candidate` / `formulation.capture` | yes | Inspect against the mapping, save a candidate or capture a regression |
| `formulation.replay` / `formulation.compare` | yes | Replay a report or compare plans with a command receipt |
| `formulation.current` / `formulation.source` | no | Active dossier and exact source snapshot. Restore the last check or solve first; otherwise reuse a plain inspection only for the same immutable revision, file and service build. |
| `workbench.experiment_plan` | no | Preview the matrix and resource cost before reserving runs |
| `workbench.experiment_final` | yes | Run selected held-out datasets separately and record their use |
| `workbench.experiment_save_finding` / `workbench.experiment_export` | yes | Bind findings to evidence and export the reviewed Markdown report |
| `workbench.explain` / `workbench.compare` | no | Constraint matches and run differences |
| `workbench.dataset` / `workbench.edits` / `workbench.changes` / `workbench.dataset_check` | no | Stored data, editable fields, lineage, validation without saving |
| `workbench.dataset_create` / `workbench.dataset_update` / `workbench.dataset_patch` / `workbench.dataset_delete` | yes | Save data, edit metadata, create a child or remove a dataset |
| `workbench.profile_save` / `workbench.profile_default` / `workbench.profile_delete` | yes | Store, choose or delete a settings profile |
| `workbench.profile_export` / `workbench.profile_import` | yes | Write or read a profile file |
| `workbench.experiment_create` / `workbench.experiment_cancel` / `workbench.experiment_delete` | yes | Queue, stop or remove a comparison |
| `workbench.move_preview` / `workbench.move_apply` | no / yes | Compute a proposed move; apply it to a child |
| `workbench.variant_source` / `workbench.variant_review` | no | Read source and preview the unified diff |
| `workbench.variant_drafts` | no | List drafts with their proposers, newest first |
| `workbench.variant_draft_save` / `workbench.variant_draft_discard` | yes | Save or remove a draft |
| `workbench.variant_create` | yes | Copy the accepted source and record its parent and accepting actor |
| `workbench.variant_check` | yes | Compare fixed plans, run a separate full-assert build and save regressions |
| `workbench.optimizer_preview` | no | Show files to be exported |
| `workbench.export` / `workbench.export_optimizer` / `workbench.export_dispatch` | yes | Export data, an optimizer or the dispatch case |
| `workbench.model_preview` / `workbench.watch` | no | Preview registration; poll with a per-desktop cursor |
| `workbench.cancel` / `workbench.run_update` | yes | Stop a run keeping its best plan; rename a run |
| `workbench.roads` / `workbench.tile` | no | Road status under global Network settings and one visible map tile |
| `workbench.trends` | no | Score history by model |
| `settings.get` | no | Network keys `network.offline`, `network.openstreetmap`, solve slots and cache usage |
| `settings.set` / `settings.reset` | yes | Edit or reset settings |
| `settings.maps` / `settings.map_area` | no | Disk inventory, covering modes and datasets, free space and current job; render a local network by inventory name |
| `settings.map_validate` | no | Ask the engine to measure the dataset offline in an isolated cache, ignoring saved travel times |
| `settings.map_download` / `settings.map_cancel` | yes | Start one staged transfer by dataset, or cancel by job ID before installation. Check Network policy at admission and publication. |
| `settings.map_progress` | no | Current service-local job ID, dataset, phase and cancellation state |
| `settings.map_keep` / `settings.map_limit` | yes | Persist per-file protection and a manual cleanup target in bytes (zero disables the target) |
| `settings.map_preview` | no | Select one network, `tiles` or `limit`; return count, bytes, affected datasets and a confirmation token |
| `settings.roads_clear` | yes | Rescan and require the matching selector and token. Skip kept networks and unknown files; refuse during transfers, tile reads or active/queued runs. |
| `settings.map_style` / `settings.set_map_style` | no / yes | Read or store the catalog or directory map appearance |

### workbench modules — the model engine surface

| Module | Purpose |
|---|---|
| `workbench.rs` (`Queue`, `engine_path`) | Launch the engine, queue solves, evaluate and inspect. Automatic slots use the smaller of OS parallelism and the allowed CPU set. Explicit limits can only reduce capacity. |
| `custom.rs` / `custom/declared.rs` | Custom models: register a solverforge-cli project, build it into `custom/<model>/<build>/`, record identity, never replace a build. `[semantics]` in `solverforge.app.toml` (places in integer microdegrees, start/end places, times, the late constraint) becomes typed accessors in the generated engine: routes when list elements have places, a timeline when records have times, else the assignment board. A declaration it cannot draw refuses the project with `invalid_semantics` before the build. |
| `datasets.rs` | Datasets from a demo, an inline plan or a `.lp`; lineage; one source of truth per dataset |
| `profiles.rs` / `settings.rs` | Settings profiles (read-only Standard per model) and effective run settings with precedence |
| `workbench/experiments.rs` | Versions (build + profile) × datasets × repeats; check against the mapped formulation or rescore with the parent |
| `ranking.rs` | Order host-reported results; no plan evaluation here |
| `insight.rs` | A plan drawn for people; what a replan changed (`view`, `compare`). The view revision includes the engine, so a rebuilt model redraws the same run. A model that measures no travel draws its routes along cached roads only. |
| `engine/host/src/view/declared.rs` | Routes and timeline from records the generated adapter read through declared semantics; lateness from the named constraint's matches, never from soft blame |
| `engine/host/src/roads.rs` / `inspect.rs` | Reuse a covering solverforge-maps network under a per-mode lock. With downloads disabled, a cache miss returns `roads_unavailable`. Build route `spans`, `access` and `gaps` (leg, endpoints and reason) at the source. Only a continuous road has a `path`. |
| `engine/host/src/solve.rs` | `progress` and `best` carry search totals; `done` adds phase times, move selector counts and timing in `telemetry`. |
| `tables.rs` / `patching.rs` / `projection.rs` | The dataset editor's reading of a plan; JSON Patch by record id; execute a complete one-hot assignment against a CLI model |
| `guards.rs` | Path guards: JSON only, canonicalized, no hidden directories; same rules for every caller |
| `handoff.rs` / `handoff/variant.rs` | Export the pinned stock workspace or a model's reviewed inputs; branch a registered model into a variant folder with before/after hashes |
| `optimizer.rs` | Source handoff for the van-loading sample, using `samples/van-loading/export/` (`export_dispatch`) |
| `streets.rs` / `tiles.rs` | Cached cartography; one visible OpenStreetMap tile per request |
| `trends.rs` / `watch.rs` / `preferences.rs` | Score history; per-desktop cursors; network preferences and local cache management |
| `limits/` | Bound parallel runs with Linux cgroups, Windows Job Objects or macOS CPU limits and a resident-memory and wall-time monitor; fail closed if enforcement fails |
| `dispatch/investigation.rs` | Proposals bound to revision + plan digest and mapping-based capacity checks |
| `commands.rs` / `commands.json` | One-shot `studio-service catalog` and `studio-service call NAME` commands, optional directory per call, required for Check |
| `process.rs` | `background(program)`: launch a long-lived child with a cleared environment |

### Service module entry points

| Item | Kind | Notes |
|---|---|---|
| `Queue::new`, `set_parallel`, `slots` | methods | Create the run queue, configure concurrency and read capacity |
| `Job`, `Service::resume_workbench` | struct, method | Live worker handle and startup recovery |
| `guards::read`, `write`, `check_path`, `project_dir` | functions | Resolve import, export and project paths outside service storage |
| `patching::apply`, `PatchError` | function, error | Apply JSON edits or report the failed operation |
| `settings::MAX_WEIGHT`, `standard`, `check`, `check_weight_names`, `check_params` | constant, functions | Profile defaults, bounds and model-specific validation |
| `settings::merge`, `merge_traced`, `apply_solve`, `with_params` | functions | Resolve precedence, retain origins and apply overrides to the request or plan |
| `commands::call` | function | Read one JSON object from standard input and return the service result |
| `optimizer::export_dispatch` | function | Write the sample optimizer package |
| `Service::experiment_plan`, `create_experiment`, `final_experiment` | methods | Preview the budget, start working runs and admit the explicit final run |

### ipc / server / client

| Item | Kind | Notes |
|---|---|---|
| `ipc::{Listener, Stream, bind, connect, exists, peer_is_owner, set_timeouts}` | module | One shape, two transports: owner-only Unix socket; Windows named pipe with a current-user DACL and `PIPE_REJECT_REMOTE_CLIENTS` |
| `server::bind(endpoint)` | fn | Refuses an endpoint another process owns |
| `server::serve(listener, service)` | fn | Accept loop; per-command locking; idle connections closed; `peer_denied` for foreign peers |
| `server::BUILD` / `probe` / `probe_error` | const / fn | Build identity + one-shot handshake probe with the failure reason |
| `client::open_project(data, path)` | fn | Opens the specified folder and verifies replay (first event sequence 1, digest = revision digest) |
| `client::ensure_service(data)` | fn | Endpoint path, probe-and-upgrade loop (40 ms ticks, 3 s deadline); spawns the sibling binary with a cleared environment |
| `client::request(data, op, project, args)` / `call(socket, command)` | fn | One command per fresh `RequestId`, actor `"ui"` |

## crates/validation — the independent judge

| Item | Kind | Notes |
|---|---|---|
| `capacity::recount` | fn | Checks declared resource quantities, forbidden pairs and placements independently of the optimizer |
| `one_hot::project` | fn | Verifies the source digest and binds declared decisions to rows, source lines and columns |
| bin `studio-check` | process | Uses HiGHS to solve the original LP/MPS and restricted neighborhoods and checks assignments against the project mapping |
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

## samples/van-loading/optimizer — the generated model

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

## crates/agent — Hermes and Pi

`pi::Session::open` leases a single Studio binding and starts the bundled Pi
with JSONL RPC. `call` correlates responses and `poll` drains events. Dropping
the session stops its process group. `pi::login::configure` uses Pi’s own auth
command. `pi_chat` maps the RPC stream into the same conversation model as
Hermes. `HarnessPicker` selects the default for new chats or filters results;
`HarnessIcon` identifies their owner. The service persists the harness and last
model alongside each binding. No transcript is transferred between owners.

Settings → Connections selects the gateway and manages the single local `studio`
server through Hermes. The status bar shows gateway address, profile, connection
state and solve host. Local solving is independent of gateway availability.
| Item | Kind | Notes |
|---|---|---|
| `attach::locate_hermes(explicit)` / `attach(&Path)` | fn | Finds a local Hermes install and reads its gateway endpoint |
| `Attach` / `Endpoint` | struct | Resolved socket/HTTP endpoint for the gateway |
| `connection::Connection` | struct | One authenticated WebSocket, JSON-RPC 2.0 frames. Local tickets require loopback; a remote session token is scoped to the entered address. |
| `protocol` | module | Client half of the canonical session wire (`hermes-gateway-v1`) |
| `gateway::Gateway` | struct | Session operations over one connection: connect, capabilities, create/resume/submit/approvals/interrupt/close |
| `auth` | module | Settings → Connections discovers the gateway's sign-in methods and exchanges a username and password for a token. |
| `secret` | module | Single-use local tickets and in-memory remote tokens. Remember me saves a verified token for one address and profile in the system credential store. |
| `fake` | module | A scripted fake Hermes gateway for tests and the desktop dev loop |
| `error::AgentError` | enum + `code()` | Stable codes for the UI; messages never include secrets |
| `Connection::open`, `call`, `next_frame`, `reply`, `close`, `Frame` | methods, enum | Send requests, receive frames, answer server calls and disconnect |
| `Gateway::connect`, `connect_remote`, `open_direct`, `has_capability`, `close` | methods | Establish and inspect a gateway connection. Chat status shows the gateway address, profile, connection state and local solve location. |
| `Gateway::create_session`, `resume`, `stage_image`, `submit`, `respond` | methods | Manage session input, attachments and replies |
| `Gateway::change_approvals`, `model_catalog`, `mutate`, `call`, `next_event`, `SessionEvent` | methods, struct | Gateway settings, requests and event delivery |
| `protocol::Fences::new`, `adopt_receipt`, `interrupt`, `correction`, `generation`, `admit`, `Admission` | methods, enum | Attribute submissions and interruptions to the correct turn |
| `Fences::snapshot`, `answer`, `mutation`, `applied`, `refused`, `protocol::undelivered_correction` | methods, function | Reconcile events, answers and rejected changes |
| `secret::Ticket::new`, `ssh::valid_host`, `Gateway::connect_ssh` | constructor, functions | Ticket wrapper and current tunnel setup |
| `fake::serve`, `attach_verdict`, `Script::new`, `calls`, `turn`, `stamp`, `stamp_later` | test helpers | Script gateway events and inspect requests |
| `Script::competing_approvals`, `lose_next_queue_reply`, `refuse_interrupts`, `busy_input_mode`, `auto_turn` | test helpers | Exercise concurrent prompts, lost replies and interruption handling |

## apps/studio — the desktop shell (CXX-Qt)

Rust side; QML consumes the observed properties through the generated
`ai.solverforge.studio` module.

The desktop refreshes a project folder through `project.open_folder` after
turns and on request. Only a changed revision replaces analysis views. A chat
advances from its matching revision; pending drafts require review. Gateway
`pending` includes claimed admissions: reconcile delivery from both states,
show only waiting admissions and recheck before `prompt.cancel`. Assistant
Markdown becomes selectable native blocks; tools update in place by call ID.

`formulation.review` takes 0–3,600,000 milliseconds (default 1,000). For
budgets above one second the IPC service releases its transaction and mutex
while the worker runs, then repeats revision, receipt and input checks before
publishing. A second long solve receives `busy`. Named primal values need no
reported objective or row section; the judge recomputes both.

| Item | Kind | Notes |
|---|---|---|
| `bridge::AppController` | QObject | Properties: backend/session state, project identity and revision, `dispatch_case`, `inspecting`, `investigation` JSON. Invokables: `initialize`, `open_project`, `open_sample`, `investigate(op, args)`, `choose_font` |
| `bridge::investigate` | method | One service round trip off the GUI thread; generation-checked result delivery; ops limited to the dispatch set |
| `bridge::launcher_options` | fn | `--data-dir` / `--project` handling, Windows `LOCALAPPDATA` fallback |
| `conversation::ConversationRust` | QObject | `QAbstractListModel` over gateway events: `connect_backend`, `send`, `respond` (approval choices), `disconnect_backend` |
| `fonts::install(data_dir)` / `choose` / `families` / `saved_family` | fn | Bundled Mona Sans, JetBrains Mono and STIX Two Math registered before QML load; a user-chosen installed family replaces the interface face only |
| `cpp/native.{h,cpp}` | C++ | The necessary native bridge only (window icon, taskbar identity) |

`Main.qml` owns navigation. The sidebar, `CommandPalette.qml` and keyboard
bindings open the same destinations. `WorkbenchView.qml` requests indexes and
opens a specific model, dataset, profile or run. `AppController::workbench`
returns tagged replies off the GUI thread. `RecordHistory.qml` owns the
experiment and artifact lists. `SettingsView.qml` owns user preferences.
A page describes each action of a record once, as `{text, icon, sequence, run}`
with optional `applies`, `enabled`, `checked` and `danger`. `IconButton.act` shows
one in a toolbar; `RecordTable.actions` and `ContextArea.actions` offer them in an
`ActionMenu`, which leaves out what does not apply. `RemovalBar.qml` asks before a
listed record is deleted, without opening it: opening held-out data is recorded.
`WorkbenchView.qml` opens the model definition without selecting a dataset or
run. Only an explicit input enables inspection and execution. Fresh experiment
and candidate selectors start empty. **Check** can open the directory picker.
`DatasetPane.qml` marks held-out inputs. `ExperimentPane.qml` previews cost,
tracks wall, CPU, memory and disk limits and exports the report.
`ExperimentMatrix.qml` separates held-out columns and opens individual repeats.
`VersionTraces.qml` shows each version's search on the selected input.
A setup can start from an input, a version or the runs marked in `RunsPane.qml`;
the first input decides the model. `CellEditor.qml` lists the choices for both.
`workbench.dataset` exposes the most recent 100 revisions, newest first.
`workbench.related` reads 12 links at a time from a dataset, or back to datasets
from a model, run, artifact, profile, experiment or Problem. Pass `kind`, `id`,
optional revision and `next` as `offset`. Null revision means no proven pin.
A run also carries its status, score, feasibility and profile version.
Opening an artifact verifies its bytes; a library link opens the current record.
`workbench.impact` takes `kind` and `id` for a dataset, experiment, profile,
custom model or Problem. The desktop submits its `impact_token` with deletion
or archive. The service rechecks the affected set in the write transaction.
`blockers` names each record in `protected_by` by kind, ID and model, so it can be opened.
Dependency guards also apply to clients that omit the optional token.
`workbench.runs` with `known` returns a `token` for the listing, and only
`unchanged` when that token still describes it.
`workbench.run` distinguishes the submitted `dataset_revision` and `source_digest`,
configured `prepared_digest` and result `plan_digest`. Unknown links are null.
`problem.targets` separates `linked` from historical `used` for models and
datasets, and `also` lists the other Problems linking to each. Its runs, like
those in `problem.activity`, carry their score, outcome and profile version. Fill and Move take the same optional Problem revision as dataset edits.
`workbench.model` with `include_versions` exposes compatible `version_choices`.
Pass the chosen `model`, `build` and `profile` alongside `dataset` to preview,
solve or evaluate. A dataset alone resolves its original reader. Standalone
runs and experiment columns use the same parent-domain and executable checks.
A draft run lives in the service, apart from anything being viewed, and survives
a restart. `from_run` copies the input, exact build, profile version, limits,
Problem and priority of a past run; an unrecorded value stays unknown instead of
taking today's default. Changing `dataset` keeps the other choices except a
freeze date. Edits carry `edit_token` as `expected_edit`, and submission needs
the previewed token. `profile_revision` selects an earlier version of a profile.
`workbench.dataset_check` without `model` asks every registered model to read
the file. Older builds of a model must declare the same data to be offered.
`RunsPane.qml` lists runs and drafts in one table; `CellEditor.qml` edits a cell.
`workbench.settings` (`run_preview` in the terminal) and `experiment_plan`
return `preview_token` for submission. A changed input, build or effective
configuration rejects a supplied token with `stale_preview` before admission.
Unfiltered `workbench.runs` returns `executions` separately from dataset runs
(100 per page, `execution_offset`, `more_executions`). `workbench.run` with an
execution ID returns its verified `execution.result` without reopening the folder.
Each execution carries its file `version` and the Problem owning that file; a
check also names the input revision it was about in `execution.checked`.
Any checked plan returns `review`, the receipt `formulation.save_candidate` needs.
Road preparation is separate from the source revision. Map inventory, travel
status and dataset export resolve the stored measurement for that revision.
Selections protect both working and held-out inputs before execution. Missing
run rows appear in `evidence_gaps` and block ranks, findings and final runs.
`VariantEditor.qml` restores drafts and shows the diff before Accept, Revise
or Discard. Accept opens `RegisterPopup.qml` for the new model. A built
variant shows fixed-plan and search results by parent dataset. Experiment
previews and saved reports flag failed or missing checks without blocking runs.
`BuildIdentity.qml` shows the source, lockfile, settings and binary digests,
compiler, target and profile below build progress and under Base build.

`PlanInspector.qml` follows solver updates, holds a drawing for inspection and
replays saved snapshots. `PlanDrawing.qml`, `RouteDrawing.qml` and
`SearchTrace.qml` present the plan and its history. `StreetTiles.qml` fetches
the visible map tiles. Use the map style selector or press `M` with the map
focused to cycle Original, Schematic, Mono and Synthwave. The project saves
only the drawing choice; switching styles preserves vehicle and stop selection.
Schematic hides both street layers. Mono and Synthwave apply a viewport-sized
monochrome effect to the same streets; the Synthwave grid is decorative.
Software rendering keeps the map interactive and labels the limited effects.
Projects → **Open the sample project** calls `client::open_sample` to install a working copy once and open it through `client::open_project`.
`CheckView.qml` links mapped violations, contributors and restricted repairs to source rows. It previews a chosen destination before applying or discarding the move. `FormulationView.qml` connects source snapshots,
`CoefficientMatrix.qml`, `CandidateCheck.qml` and `CapacityVolume.qml`.
`Theme.qml` provides the shared typography, spacing, colours (with the derived
`heldOut` and categorical `series`), `sizeMath` and the one `motion` duration;
`Main.qml` sets the application palette from it so stock controls stay graphite.
Every font size scales with `Theme.textScale` (Settings → Text size, live).
Settings → Interface size is stored by `settings.rs` and handed to Qt as
`QT_SCALE_FACTOR` in `main.rs` before the application exists; **Restart to
apply** calls `relaunch` and quits, while the project service keeps running.
A catalog page in `WorkbenchView.qml` counts as `vacant`, and lets the wallpaper
through, only after the service has answered for that page (`indexed`).

Shared visual components (`docs/studio/direction/DIRECTION.md` §6):

| Component | Use |
|---|---|
| `Sigil.qml`, `Digest.qml` | The face of a digest: mirrored 5×5 mark, plus the 8-character prefix |
| `Witness.qml` | One authority's verdict: edge, shape, word, detail |
| `Comb.qml` | A bin as counted slots against a capacity wall; contributors in amber |
| `EquationText.qml` | LP row typeset in STIX Two Math (italic variables, real subscripts, ≤ ≥) |
| `SpecRow.qml` | Label, dotted leader, value (digest values carry a sigil) |
| `ScoreReadout.qml` | `0hard/-2medium/-9soft` as aligned levels; broken hard in coral |
| `ConstraintMix.qml` | Constraint total and its hard / medium / soft split as one bar |
| `Meter.qml` | Spend against a limit in countable segments |
| `RuleList.qml` | A set of conditions, one marked line each |
| `Vacancy.qml` | An empty destination: its title and the operations that fill it |

The chat carries the selection as `scope` (`{tags, text}`) on the conversation:
tags show above the composer, and the text is sent ahead of the next message.

## Process contracts

- **Desktop ↔ service**: one JSON command per line over the per-user endpoint;
  upgrade by `BUILD` comparison; replay verified after open.
- **Service ↔ worker**: the service snapshots the exact stored formulation to a
  temp file, spawns `studio-check` (`STUDIO_DISPATCH_WORKER` overrides the
  path for tests), clears the environment, enforces a 3-second wall clock, and
  rejects output whose `seeded` flag is true or whose echoed source differs.
- **CLI (dispatch crate)**: `dispatch evaluate --c100 <van> --c101 <van>`,
  `dispatch solve [--pin-c101]`, `dispatch demo-data [--size standard]`.

## Service contracts

The [browser build](apps/studio/web/README.md) runs the shared interface in
WebAssembly. `apps/web` authenticates the local owner and checks the origin
before forwarding UI operations to the same native project service inside the
container. The browser sends revision and request IDs with writes. Pi is the
only web harness. Desktop keeps local IPC and both harnesses.

**One authority for each fact.**

- Each harness owns its sessions, permissions, approvals, isolation and model access.
- The project service owns projects, revisions, runs, experiments and artifacts.
- SolverForge owns search and its own score.
- HiGHS owns mathematical results for one formulation.
- The judge decides whether an assignment satisfies the business rules, from the practitioner's mapping, without calling any optimizer's score.
- The UI shows these records. Agent text never writes a score or approves a change.

| Path | Owns | Must never own |
|---|---|---|
| `apps/studio/` | The executable, CXX-Qt objects and list models, QML, accessibility, window state, native dialogs | SQL, solver logic, credentials in QML |
| `crates/project/` | Typed IDs, revisions, candidates, check reports, comparison rules | Qt, network, process launch |
| `crates/service/` | SQLite, artifacts, command dispatch, event journal, run queue, resource limits, experiments, project operations | Scoring code, agent permissions |
| `crates/agent/` | Hermes discovery and sign-in, Pi RPC, session ownership and recovery | A second agent loop, provider setup, permission rules |
| `crates/validation/` | The judge: mapping recount, formulation checks, reduction of failing cases, the `studio-check` worker | Calling an optimizer's score function |
| `workers/highs/` | Safe wrapper over pinned HiGHS: reading, solving, bounds, completion, restricted repair | UI callbacks, shared handles across jobs |
| `engine/` | Studio's model host (`host/`), app (`app/`), the four stock models (`models/`), test model (`testkit/`), runtime pins (`runtime/`) | Reformulating a user's rules |
| `samples/van-loading/` | The sample project: `load.lp`, its mapping, data, the SolverForge model with the seeded fault | Code Studio depends on |

**Studio owns its engine.** `engine/` is Studio source: change it like any other Studio code. Its models remain SolverForge models: search runs through `SolverManager`, scoring is incremental, and models are generated with `solverforge new`/`generate`. User models are registered SolverForge CLI projects; Studio generates a small engine crate for each one over `engine/host`.

**Process model.** A per-user service starts on demand behind an owner-only Unix socket or Windows named pipe with peer checks. There is one writer per project. A solve keeps running after the desktop closes. A crash marks unrecoverable work interrupted, keeps the last saved best plan, and never charges a duplicate request twice.

### Durable records

- **Problem:** a stable ID and versioned definition. It owns formulations, runs and experiments (`*_owner`, one row each) and uses shared models, datasets and sessions. A scoped submission carries `problem` and `problem_revision`; the run or experiment keeps that pair through edits and archive, and an experiment's runs follow it. A null revision means the work was filed later. No directory or session implies a Problem.
- **Experiment:** ordered `experiment_input` rows pin the selected revisions. Each admitted repeat has an `experiment_cell` with an expected run ID, build and profile revision. Held-out cells exist only after final admission. `members` records new admissions. `recorded_members` retains unambiguous legacy receipt evidence. An input may have many reviews. The `checks` map selects one artifact per ambiguous dataset; `experiment_input.review` pins it for working and held-out runs. A matrix with linked checks requires `accept_checks` and the matching preview token covering the source owner and mapping. Missing or inconsistent evidence blocks ranking and findings.
- **Library:** service startup and custom model registration install examples and Standard profiles transactionally. Catalog reads never seed records or select an input. Removed examples stay removed.
- **Profile version:** saves append to `wb_profile_versions`. A run uses the profile it names, else the exact version its Problem prefers, else the model default, and records `profile_revision` beside its frozen settings.
- **Directory** (`project` on the legacy wire): stable ID, name, folder, revision graph. Portable sources and inputs stay in the project; connection state, the job database, credentials and builds stay outside it. SQLite with transactions, foreign keys and schema versions. Blobs are stored by SHA-256 through a temporary file, checksum and atomic rename before any reference commits.
- **Revision:** immutable digest of formulation, mapping, data, source, checker and assumptions, with parents and typed changes. It hashes actual bytes, including uncommitted ones. Changing a rule marks later results stale without rewriting earlier verdicts.
- **Candidate:** instance digest, stable assignments, ordered lists, explicit unassigned set, pins and units. Row numbers are never identities. Each field links to its source row and rule where a mapping exists; missing mappings are visible.
- **Run:** revision, build identity, effective settings with their origins, seed, budget, trajectory, termination, best plan, search telemetry and check report. Queue wait, build, search, checking and end-to-end time are kept separate.
- **Experiment:** optimizer versions (model build + profile), datasets, repeats, judge, budget, which datasets are held out, and the results.
- **Finding:** a claim, its conditions, its evidence runs and what superseded it. Findings never depend on agent memory.

### Commands

Each operation has a typed input, output, stable error codes, progress events and one native control. The desktop and Hermes call the same operation and produce the same records.

- Writes carry an idempotency key per project and caller: the same key and body return the original receipt, and a changed body conflicts.
- Schema 50 keeps ordinary replies inline (`receipts.report_ref=0`). For a formulation report over 32 KiB, `report_ref=1` stores the artifact digest and the original `review`, `regressions`, `prior_checks`, `candidate_targets` and `ok` fields when present. Replay verifies the digest before restoring that envelope; a missing or altered report returns `invalid_artifact` without rerunning the worker. After the schema transaction commits, the service converts only exact JSON round trips in the background. Restart resumes pending work. An inspection is reusable only for the same revision, file and service build; a saved check or solve wins. After commit, compaction requires free space of at least twice the database size; otherwise SQLite reuses the freed pages.
- Reads return current state.
- A stale write is refused with the current revision.
- `preview` returns an immutable proposed change with the original digest, check report and expiry.
- `apply` rechecks revision, parent and digest in one transaction.

Events are stored as `(job, attempt, sequence, monotonic time, kind, payload)`; clients replay after a cursor. Run states: `queued → running → judging → completed`, plus `invalid`, `failed`, `cancelled`, `interrupted`. Job status and the solver's own termination stay separate. "Cancelled with a best plan" is incomplete, not failed. "No plan yet" is not "infeasible".

### Harnesses

Hermes and Pi are peers. Bind each conversation permanently to its original owner. Keep concurrent chats independent, including drafts, pending actions and recovery. Index only Studio-created session metadata. Search by harness, project, model and text. Never transfer memory or automatically switch owners.

Ship Pi as an unmodified standalone executable. Rust uses one persistent JSONL RPC connection over stdio per active Pi conversation. Pi runs locally with the user’s account access; project trust controls startup resources, not tool reach. Studio neither adds policy nor equates Pi with a sandbox. Keep private agent data outside projects. Sign-in belongs to Pi. Keep existing service path, revision, receipt and resource checks for all callers.

### Hermes integration

1. **Connect to any gateway.** Either local discovery through `hermes gateway attach`, or an address the user enters (`ws`, `wss`, `http`, `https`, any host). Sign-in is the gateway's own: session token or username and password; OAuth is refused clearly until supported. Remote tokens stay in memory by default. Only **Remember me** saves a verified token in OS credential storage for that gateway and profile. Never save a password. There is no SSH. The status bar shows gateway, profile, where solves run (always this computer) and connection state. Without a connection, everything local keeps working.
2. **Sessions.** Test real `session.create`, `prompt.submit`, streaming, tool progress, approval, clarification, cancellation and `session.resume`. Request, input, admission and session IDs stay distinct. An unanswered submission is resolved before anything is resent. A dropped connection never authorizes resending a write.
3. **Tools.** Like Hermes Desktop, Studio uses the tools the unmodified gateway already provides in the session workspace. No Hermes extension, Studio MCP server or profile edits. Hermes controls tool availability, isolation and approvals. Project operations stay in the Rust service. The ordinary terminal can use them where it can reach the project and service. A remote gateway does not imply access to local files. Switching tabs never redirects a pending operation.
4. **Persistence.** Sessions, drafts, attachments, search, rename and resumable work survive restarts. Switching profiles never mixes sessions. Deleting a session never deletes a project. Auto-resume is opt-in per project.
5. **Agent workflow.** Inspect the sources and findings, state the change and the hypothesis, propose a diff in a separate folder, build, run and check, and attach the evidence to a finding. The user reviews, accepts, revises or discards in the same screen. The trusted side (formulation, mapping, judge, parent model) is never edited to make a check pass.
6. **Integrity.** The same path checks apply to every caller, including symlinks. Imported projects, build scripts and tool output are treated as untrusted. Studio shows the real host, path, command and any data leaving the machine, and strips inherited secrets from child processes.

### Operation boundaries

| Operations | Where in the desktop, and what must hold | Boundary tests |
|---|---|---|
| `status`, `models`, `model` | Engine status, catalog, descriptors, score levels, typed parameters | Wrong executable refused |
| `model_register`, `model_build`, `model_remove`, `variant_*` | Add a project, build with progress, show the build identity, refuse stale builds, branch and review variants | Failed build and version mismatch visible; removal keeps source files |
| `dataset_*`, `edits`, `changes` | Create, check without saving, edit, patch by ID, lineage, held-out mark | Exactly one source; stale or ambiguous writes refused |
| `profile_*` | Typed weights and settings, the default profile, JSON round trip | Unknown rules, wrong units and edits to Standard refused |
| `solve`, `evaluate`, `run`, `runs`, `cancel` | Background solves with priority, progress, search telemetry, stop keeping the best plan | A dead worker never stays "solving" |
| `explain`, `compare` | Constraint and entity matches, deltas, plans side by side | Scores under different weights are re-judged or refused |
| `fill`, `fill_apply` | Rank placements for an open item, apply one to a child | No implicit first choice; pins respected |
| `experiment_*`, `trends` | Optimizer versions × datasets × repeats, shared budget, live cells, search measurements, held-out final run, trends | Incompatible data refused; over-budget work never admitted |
| `check_*` | Formulation and mapping check, move preview, apply, discard, capture a regression | Unmapped decisions shown; a judge error is "unknown" |
| `export`, `export_optimizer` | One dataset or run; a complete optimizer folder | Missing plan, protected path, conflicting sources refused |

Cross-cutting rules:

- **Settings precedence:** model defaults, parent dataset, profile, one-off overrides, dataset settings; later wins, and the winning source is shown per field.
- **Limits:** 200 MiB per dataset file, 200 runs per experiment, 50 profiles per model, weights 0–1,000,000. Tested at the boundary and one past it.
- **Models:** employee scheduling, task scheduling, pickup and delivery routing, field service routing and registered CLI projects. Every descriptor field is supported, not just the demo fields.
- **Roads:** the engine measures roads for new areas, keeps user travel matrices, and draws only real road geometry. A leg with no road is a visible gap with a reason, never a straight line. Downloads follow the global Network settings (offline, OpenStreetMap); there are no per-dataset grants.
