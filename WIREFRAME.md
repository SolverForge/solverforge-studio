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
| `project.context` / `project.rename` | no / yes | Current project snapshot; change the display name |
| `conversation.current` / `conversation.list` | no | Active association and saved sessions |
| `conversation.reserve` / `conversation.bind` / `conversation.title` | yes | Reserve before session creation, bind the gateway ID, update the title |
| `events.replay` | no | Journal replay from `(attempt, cursor)` |
| `check.inspect` / `check.current` | yes / no | Inspect the stored formulation; read the cached dossier |
| `check.capture` / `check.focus` / `check.import` | yes | Save a regression, select a mapped ID, import an assignment |
| `check.preview` / `check.apply` / `check.discard` | yes | Reserve a revision-bound repair, create a child plan or discard the proposal |
| `formulation.review` / `formulation.save_candidate` / `formulation.capture` | yes | Inspect against the mapping, save a candidate or capture a regression |
| `formulation.replay` / `formulation.compare` | yes | Replay a report or compare plans with a command receipt |
| `formulation.current` / `formulation.source` | no | Active dossier and exact source snapshot |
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
| `settings.set` / `settings.reset` / `settings.roads_clear` | yes | Edit or reset settings, or clear cached roads |
| `settings.map_style` / `settings.set_map_style` | no / yes | Read or store the project's map appearance |

### workbench modules — the model engine surface

| Module | Purpose |
|---|---|
| `workbench.rs` (`Queue`, `engine_path`) | Launch the engine, queue solves, evaluate and inspect. Automatic slots use the smaller of OS parallelism and the allowed CPU set. Explicit limits can only reduce capacity. |
| `custom.rs` | Custom models: register a solverforge-cli project, build it into `custom/<model>/<build>/`, record identity, never replace a build |
| `datasets.rs` | Datasets from a demo, an inline plan or a `.lp`; lineage; one source of truth per dataset |
| `profiles.rs` / `settings.rs` | Settings profiles (read-only Standard per model) and effective run settings with precedence |
| `workbench/experiments.rs` | Versions (build + profile) × datasets × repeats; check against the mapped formulation or rescore with the parent |
| `ranking.rs` | Order host-reported results; no plan evaluation here |
| `insight.rs` | A plan drawn for people; what a replan changed (`view`, `compare`) |
| `engine/host/src/roads.rs` / `inspect.rs` | Reuse a covering solverforge-maps network under a per-mode lock. With downloads disabled, a cache miss returns `roads_unavailable`. Build route `spans`, `access` and `gaps` (leg, endpoints and reason) at the source. Only a continuous road has a `path`. |
| `engine/host/src/solve.rs` | `progress` and `best` carry search totals; `done` adds phase times, move selector counts and timing in `telemetry`. |
| `tables.rs` / `patching.rs` / `projection.rs` | The dataset editor's reading of a plan; JSON Patch by record id; execute a complete one-hot assignment against a CLI model |
| `guards.rs` | Path guards: JSON only, canonicalized, no hidden directories; same rules for every caller |
| `handoff.rs` / `handoff/variant.rs` | Export the pinned stock workspace or a model's reviewed inputs; branch a registered model into a variant folder with before/after hashes |
| `optimizer.rs` | Source handoff for the van-loading sample, using `samples/van-loading/export/` (`export_dispatch`) |
| `streets.rs` / `tiles.rs` | Cached cartography; one visible OpenStreetMap tile per request |
| `trends.rs` / `watch.rs` / `preferences.rs` | Score history; per-desktop cursors; network preferences and local cache management |
| `limits/` | Bound parallel runs with Linux cgroups or Windows Job Objects; refuse launch when enforcement fails |
| `dispatch/investigation.rs` | Proposals bound to revision + plan digest and mapping-based capacity checks |
| `commands.rs` / `commands.json` | One-shot `studio-service catalog` and `studio-service call NAME` commands, project selected per call |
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
`DatasetPane.qml` marks held-out inputs. `ExperimentPane.qml` previews cost,
tracks wall, CPU, memory and disk limits and exports the report.
`ExperimentMatrix.qml` separates held-out columns and opens individual repeats.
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
